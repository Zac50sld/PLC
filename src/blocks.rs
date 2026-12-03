//! Lógica de los bloques: temporizador (`%TMn`), contador (`%Cn`) y tambor (`%DRn`).
//!
//! Cada bloque se actualiza una vez por scan con el valor de sus pines de entrada.
//! Los tiempos se llevan en milisegundos; `dt_ms` es lo que avanzó el reloj
//! desde el scan anterior.

use crate::model::StepState;

/// Valor máximo de un contador en el M221.
pub const COUNTER_MAX: u32 = 9999;

/// Milisegundos de la base de tiempo (`OneSecond`, `OneHundredMilliSeconds`, ...).
/// Si falta o no se reconoce se toma 1 s.
pub fn base_ms(base: Option<&str>) -> u64 {
    match base {
        Some(b) if b.contains("Hundred") => 100,
        Some(b) if b.contains("TenMilli") => 10,
        Some(b) if b.contains("OneMilli") => 1,
        Some(b) if b.contains("Minute") => 60_000,
        Some(b) if b.contains("Second") => 1_000,
        _ => 1_000,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerKind {
    /// Retardo a la conexión.
    Ton,
    /// Retardo a la desconexión.
    Tof,
    /// Pulso.
    Tp,
}

impl TimerKind {
    pub fn from_cfg(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "TOF" => TimerKind::Tof,
            "TP" => TimerKind::Tp,
            _ => TimerKind::Ton,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TimerState {
    /// `%TMn.V`: cuenta en unidades de la base de tiempo (no pasa del preset).
    pub value: u64,
    /// `%TMn.Q`
    pub q: bool,
    elapsed_ms: u64,
    running: bool,
    prev_in: bool,
}

impl TimerState {
    /// Avanza un scan y devuelve `Q`.
    ///
    /// El tiempo se mide desde el scan en que `IN` sube: en ese scan vale 0 y
    /// en cada scan siguiente suma `dt_ms`.
    pub fn update(
        &mut self,
        kind: TimerKind,
        preset: u64,
        base_ms: u64,
        input: bool,
        dt_ms: u64,
    ) -> bool {
        let base = base_ms.max(1);
        let limit = preset.saturating_mul(base);
        let rising = input && !self.prev_in;
        let falling = !input && self.prev_in;

        match kind {
            TimerKind::Ton => {
                if input {
                    if rising {
                        self.elapsed_ms = 0;
                    } else {
                        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);
                    }
                    self.value = (self.elapsed_ms / base).min(preset);
                    self.q = self.elapsed_ms >= limit;
                    self.running = !self.q;
                } else {
                    self.elapsed_ms = 0;
                    self.value = 0;
                    self.q = false;
                    self.running = false;
                }
            }
            TimerKind::Tof => {
                if input {
                    self.q = true;
                    self.elapsed_ms = 0;
                    self.value = 0;
                    self.running = false;
                } else {
                    if falling && self.q {
                        self.running = true;
                        self.elapsed_ms = 0;
                    } else if self.running {
                        self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);
                    }
                    if self.running {
                        self.value = (self.elapsed_ms / base).min(preset);
                        if self.elapsed_ms >= limit {
                            self.q = false;
                            self.running = false;
                            self.value = preset;
                        }
                    }
                }
            }
            TimerKind::Tp => {
                if rising && !self.running {
                    self.running = true;
                    self.elapsed_ms = 0;
                    self.q = true;
                    self.value = 0;
                } else if self.running {
                    self.elapsed_ms = self.elapsed_ms.saturating_add(dt_ms);
                }
                if self.running {
                    self.value = (self.elapsed_ms / base).min(preset);
                    if self.elapsed_ms >= limit {
                        self.running = false;
                        self.q = false;
                        self.value = preset;
                    }
                } else if !input {
                    self.value = 0;
                }
            }
        }

        self.prev_in = input;
        self.q
    }
}

#[derive(Debug, Clone, Default)]
pub struct CounterState {
    /// `%Cn.V` (0..=9999)
    pub value: u32,
    /// `%Cn.E`: cuenta descendente que pasó de 0 a 9999.
    pub e: bool,
    /// `%Cn.D`: el valor es igual al preset.
    pub d: bool,
    /// `%Cn.F`: cuenta ascendente que pasó de 9999 a 0.
    pub f: bool,
    prev_cu: bool,
    prev_cd: bool,
}

impl CounterState {
    /// Un scan. `CU` y `CD` cuentan en el flanco de subida; `R` (reset) manda sobre `S` (set).
    pub fn update(&mut self, preset: u32, r: bool, s: bool, cu: bool, cd: bool) {
        let cu_edge = cu && !self.prev_cu;
        let cd_edge = cd && !self.prev_cd;
        self.prev_cu = cu;
        self.prev_cd = cd;

        if r {
            self.value = 0;
            self.e = false;
            self.f = false;
        } else if s {
            self.value = preset.min(COUNTER_MAX);
            self.e = false;
            self.f = false;
        } else {
            if cu_edge {
                if self.value >= COUNTER_MAX {
                    self.value = 0;
                    self.f = true;
                    self.e = false;
                } else {
                    self.value += 1;
                    self.f = false;
                    self.e = false;
                }
            }
            if cd_edge {
                if self.value == 0 {
                    self.value = COUNTER_MAX;
                    self.e = true;
                    self.f = false;
                } else {
                    self.value -= 1;
                    self.e = false;
                    self.f = false;
                }
            }
        }
        self.d = self.value == preset;
    }
}

#[derive(Debug, Clone, Default)]
pub struct DrumState {
    /// `%DRn.S`: paso actual (desde 0).
    pub step: usize,
    /// `%DRn.F`: el paso actual es el último.
    pub f: bool,
    prev_u: bool,
    initialized: bool,
}

impl DrumState {
    /// Un scan. `R` vuelve al paso 0; `U` avanza un paso en el flanco de subida
    /// y después del último vuelve al primero. Devuelve `true` si hay que
    /// escribir las salidas del tambor (primer scan, cambio de paso o reset).
    pub fn update(&mut self, steps_number: usize, r: bool, u: bool) -> bool {
        let n = steps_number.max(1);
        let u_edge = u && !self.prev_u;
        self.prev_u = u;
        let before = self.step;
        let first = !self.initialized;
        self.initialized = true;

        if r {
            self.step = 0;
        } else if u_edge {
            self.step = (self.step + 1) % n;
        }
        self.f = self.step == n - 1;
        first || r || self.step != before
    }
}

/// ¿El paso `step` del bit está encendido?
pub fn drum_step_on(steps: &[StepState], step: usize) -> bool {
    steps.get(step) == Some(&StepState::On)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bases_de_tiempo() {
        assert_eq!(base_ms(Some("OneSecond")), 1000);
        assert_eq!(base_ms(Some("OneHundredMilliSeconds")), 100);
        assert_eq!(base_ms(Some("TenMilliSeconds")), 10);
        assert_eq!(base_ms(Some("OneMilliSecond")), 1);
        assert_eq!(base_ms(Some("OneMinute")), 60_000);
        assert_eq!(base_ms(None), 1000);
    }

    #[test]
    fn ton_cuenta_y_se_reinicia() {
        let mut t = TimerState::default();
        let mut qs = Vec::new();
        for _ in 0..5 {
            qs.push(t.update(TimerKind::Ton, 3, 100, true, 100));
        }
        assert_eq!(qs, vec![false, false, false, true, true]);
        assert_eq!(t.value, 3);
        assert!(!t.update(TimerKind::Ton, 3, 100, false, 100));
        assert_eq!(t.value, 0);
    }

    #[test]
    fn tof_mantiene_q_despues_de_bajar() {
        let mut t = TimerState::default();
        assert!(t.update(TimerKind::Tof, 2, 100, true, 100));
        let mut qs = Vec::new();
        for _ in 0..4 {
            qs.push(t.update(TimerKind::Tof, 2, 100, false, 100));
        }
        assert_eq!(qs, vec![true, true, false, false]);
    }

    #[test]
    fn tp_da_un_pulso_fijo() {
        let mut t = TimerState::default();
        let mut qs = Vec::new();
        for _ in 0..5 {
            qs.push(t.update(TimerKind::Tp, 2, 100, true, 100));
        }
        assert_eq!(qs, vec![true, true, false, false, false]);
    }

    #[test]
    fn contador_cuenta_en_flanco_y_da_vuelta() {
        let mut c = CounterState::default();
        for _ in 0..3 {
            c.update(3, false, false, true, false);
            c.update(3, false, false, false, false);
        }
        assert_eq!(c.value, 3);
        assert!(c.d);
        c.update(3, false, false, true, false);
        c.update(3, false, false, true, false);
        assert_eq!(c.value, 4);
        c.update(3, true, false, false, false);
        assert_eq!(c.value, 0);

        c.update(3, false, false, false, true);
        assert_eq!(c.value, COUNTER_MAX);
        assert!(c.e);
    }

    #[test]
    fn tambor_avanza_y_vuelve() {
        let mut d = DrumState::default();
        assert!(d.update(2, false, false));
        assert_eq!(d.step, 0);
        assert!(!d.f);
        assert!(d.update(2, false, true));
        assert_eq!((d.step, d.f), (1, true));
        assert!(!d.update(2, false, true));
        d.update(2, false, false);
        assert!(d.update(2, false, true));
        assert_eq!(d.step, 0);
        d.update(2, false, false);
        d.update(2, false, true);
        assert!(d.update(2, true, false));
        assert_eq!(d.step, 0);
    }
}
