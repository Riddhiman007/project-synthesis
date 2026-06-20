use crate::millis::millis;

pub(crate) struct BeatDetector {
    min: u32,
    max: u32,
    current_heartbeat_time:u32,
    last_heartbeat_time: u32,
}

impl BeatDetector {
    pub(crate) fn init() -> Self {
        Self {
            min: 0,
            max: 0,
            current_heartbeat_time: millis(),
            last_heartbeat_time: 0,
        }
    }

    pub(crate) fn update(&mut self, dc_ir: u32) {
        if dc_ir > self.max {
            self.max = dc_ir;
            self.update_timers();
        }
        if dc_ir < self.min {
            self.min = dc_ir;
            self.update_timers();
        }
    }

    fn update_timers(&mut self) {
        self.last_heartbeat_time=self.current_heartbeat_time;
        self.current_heartbeat_time=millis();
    }
    pub(crate) fn get_beat(&self) -> u32 {
        (self.max - self.min)*60_000 / (self.current_heartbeat_time-self.last_heartbeat_time)
    }
}
