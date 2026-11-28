pub struct HeartRateTracker {
    pub(crate) dc_estimate: i32,
    pub(crate) ac_filtered: i32,
    pub(crate) prev_ac: i32,
    pub(crate) peak_level: i32,
    pub(crate) last_beat_ms: u32,
    pub(crate) bpm_avg: u32,
}

impl HeartRateTracker {
    pub const fn new() -> Self {
        Self {
            dc_estimate: 0,
            ac_filtered: 0,
            prev_ac: 0,
            peak_level: 80,
            last_beat_ms: 0,
            bpm_avg: 0,
        }
    }

    pub fn update(&mut self, ir: u32, now_ms: u32) -> Option<u32> {
        if ir < 5_000 {
            self.dc_estimate = 0;
            self.ac_filtered = 0;
            self.prev_ac = 0;
            self.peak_level = 80;
            self.last_beat_ms = 0;
            self.bpm_avg = 0;
            return None;
        }

        let ir_i32 = ir as i32;

        // 1. Faster DC tracking (alpha = 1/8) so finger pressure shifts recover quickly
        if self.dc_estimate == 0 {
            self.dc_estimate = ir_i32;
        } else {
            self.dc_estimate += (ir_i32 - self.dc_estimate) >> 3;
        }

        // 2. Smooth high-frequency jitter on the AC wave
        let raw_ac = ir_i32 - self.dc_estimate;
        self.ac_filtered = (self.ac_filtered + raw_ac) >> 1;

        // Track dynamic peak height and slowly decay it so shallow beats aren't missed
        if self.ac_filtered > self.peak_level {
            self.peak_level = self.ac_filtered;
        } else {
            self.peak_level = (self.peak_level * 31) >> 5; // Gentle decay
            if self.peak_level < 30 {
                self.peak_level = 30;
            }
        }

        // Adaptive threshold = 50% of recent pulse height (ignores the smaller dicrotic notch)
        let threshold = self.peak_level >> 1;
        let delta = now_ms.wrapping_sub(self.last_beat_ms);

        // 3. Refractory period (delta >= 400ms caps false double-beats above 150 BPM)
        if self.prev_ac < threshold && self.ac_filtered >= threshold && delta >= 400 {
            if delta <= 1500 {
                let instant_bpm = 60_000 / delta;
                if self.bpm_avg == 0 {
                    self.bpm_avg = instant_bpm;
                } else {
                    self.bpm_avg = (self.bpm_avg * 3 + instant_bpm) / 4;
                }
            }
            self.last_beat_ms = now_ms;
        }

        self.prev_ac = self.ac_filtered;

        if self.bpm_avg > 0 {
            Some(self.bpm_avg)
        } else {
            None
        }
    }
}

/// Calculates SpO2 percentage from a buffer of raw masked Red and IR samples.
/// Recommended buffer size: 100 to 200 samples (1–2 seconds at 100Hz).
pub fn calculate_spo2(red_buf: &[u32], ir_buf: &[u32]) -> Option<f32> {
    let n = red_buf.len() as f32;
    if n == 0.0 || red_buf.len() != ir_buf.len() {
        return None;
    }

    // 1. Calculate DC (Mean)
    let dc_red = red_buf.iter().map(|&x| x as f32).sum::<f32>() / n;
    let dc_ir = ir_buf.iter().map(|&x| x as f32).sum::<f32>() / n;

    // Finger-off check (adjust threshold based on your ~104 baseline)
    if dc_ir < 5_000.0 || dc_red < 5_000.0 {
        return None;
    }

    // 2. Calculate AC (RMS of signal minus DC)
    let ac_red_sq_sum: f32 = red_buf
        .iter()
        .map(|&x| {
            let diff = (x as f32) - dc_red;
            diff * diff
        })
        .sum();
    let ac_ir_sq_sum: f32 = ir_buf
        .iter()
        .map(|&x| {
            let diff = (x as f32) - dc_ir;
            diff * diff
        })
        .sum();

    let ac_red = unsafe { core::intrinsics::sqrtf32(ac_red_sq_sum / n) }; // Use .sqrt() if using std
    let ac_ir = unsafe { core::intrinsics::sqrtf32(ac_ir_sq_sum / n) };
    // let ac_red = libm::sqrtf(ac_red_sq_sum / n);
    // let ac_ir = libm::sqrtf(ac_ir_sq_sum / n);
    // 3. Ratio of Ratios (R)
    let r = (ac_red / dc_red) / (ac_ir / dc_ir);

    // 4. Maxim Quadratic Calibration Curve
    let spo2 = -45.060 * (r * r) + 30.354 * r + 94.845;
    // Some(spo2)
    Some(spo2.clamp(0.0, 100.0))
}
