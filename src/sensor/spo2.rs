/// Moving average fn will be used to calculate the DC.
/// w(t) = (1-alpha)x(t) + alpha*w(t-1)
/// DC = w(t) [approx.]
/// we will take value of alpha as 224/256 as its
/// very efficient to divide any number by 256
/// as its the 8th power of 2, so the processor will need
/// zero cost ops as only a byte needs to be shifted

pub struct SpO2Calculator {
    last_sample: u32,
    current_sample: u32,
    is_initialized: bool,
}

impl SpO2Calculator {
    /// alpha = 224/256
    const NUMERATOR_ALPHA: u8 = 224;
    /// 256 - NUMERATOR_ALPHA
    const ONE_MINUS_NUMERATOR_ALPHA: u8 = 32;

    pub(crate) fn init() -> Self {
        Self {
            last_sample: 0,
            current_sample: 0,
            is_initialized: false,
        }
    }

    #[inline(always)]
    pub(crate) fn update(&mut self, sample: u32) {
        self.current_sample = sample;
        if !self.is_initialized {
            self.last_sample = sample;
            self.is_initialized = true
        } else {
            // setting the last_value as DC of this value
            // for next iteration.
            let w = (sample * Self::NUMERATOR_ALPHA as u32
                + Self::ONE_MINUS_NUMERATOR_ALPHA as u32 * self.last_sample)
                >> 8;
            self.last_sample = w;
        }
    }

    #[inline(always)]
    pub fn dc(&self) -> u32 {
        self.last_sample
    }

    #[inline(always)]
    pub fn ac(&self) -> u32 {
        self.current_sample - self.last_sample
    }
}
