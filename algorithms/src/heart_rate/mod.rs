use oximeter_core::ImplHeartRateTracker;

pub struct DefaultHeartRateTracker {
    pub(crate) dc_estimate: i32,
    pub(crate) ac_filtered: i32,
    pub(crate) prev_ac: i32,
    pub(crate) peak_level: i32,
    pub(crate) last_beat_ms: u32,
    pub(crate) bpm_avg: u32,
}

impl DefaultHeartRateTracker {
    pub const fn init() -> Self {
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

impl ImplHeartRateTracker for DefaultHeartRateTracker {
    fn update_heart_rate(&mut self, ir: u32, now_ms: u32) -> Option<u32> {
        self.update(ir, now_ms)
    }
}
