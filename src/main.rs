#![no_std]
#![no_main]
#![allow(internal_features)]
#![feature(abi_avr_interrupt)]
#![feature(core_intrinsics)]
#![feature(slice_as_chunks)]

use algorithms::spo2::fixed_window::*;
use avr_device::interrupt;
use core::cell::RefCell;
use panic_halt as _;
use utils::{millis_init, println};

const LCD_ADDRESS: u8 = 0x27;
type Console = arduino_hal::hal::usart::Usart0<arduino_hal::DefaultClock>;
pub static CONSOLE: interrupt::Mutex<RefCell<Option<Console>>> =
    interrupt::Mutex::new(RefCell::new(None));

const WINDOW_SIZE: usize = 50;
#[arduino_hal::entry]
fn main() -> ! {
    let dp = arduino_hal::Peripherals::take().unwrap();
    let pins = arduino_hal::pins!(dp);
    let serial = arduino_hal::default_serial!(dp, pins, 57600);
    utils::console::put_console(serial);

    millis_init(dp.TC0);
    unsafe {
        avr_device::interrupt::enable();
    }
    let i2c = arduino_hal::i2c::I2c::new(
        dp.TWI,
        pins.a4.into_pull_up_input(),
        pins.a5.into_pull_up_input(),
        50000,
    );
    let i2c_ref = RefCell::new(i2c);

    let mut delay = arduino_hal::Delay::new();
    let mut lcd_i2c = embedded_hal_bus::i2c::RefCellDevice::new(&i2c_ref);
    let mut lcd = lcd_lcm1602_i2c::sync_lcd::Lcd::new(&mut lcd_i2c, &mut delay)
        .with_address(LCD_ADDRESS)
        .with_cursor_on(false) // no visible cursos
        .with_rows(2) // two rows
        .init()
        .unwrap();
    // let _ = lcd.backlight(lcd_lcm1602_i2c::Backlight::Off);

    let sensor =
        max3010x::Max3010x::new_max30102(embedded_hal_bus::i2c::RefCellDevice::new(&i2c_ref));
    let mut oximeter = FixedWindowOximeter::<'_, _, WINDOW_SIZE, _>::new(
        sensor,
        &mut lcd,
        Default::default(),
        FixedWindowSpo2Calculator,
        algorithms::heart_rate::DefaultHeartRateTracker::init(),
    );

    oximeter.config_sensor(|sensor| {
        let res = sensor
            .get_revision_id()
            .inspect_err(oximeter_error_handler)
            .unwrap();
        let _ = sensor.clear_fifo();
        println!("Revision id: {}", res);
        let _ = sensor.set_pulse_amplitude(max3010x::Led::All, 100);
        let _ = sensor.set_adc_range(max3010x::AdcRange::Fs16k);
        let _ = sensor.set_sampling_rate(max3010x::SamplingRate::Sps50);
        let _ = sensor.set_pulse_width(max3010x::LedPulseWidth::Pw411);
    });

    loop {
        oximeter.update();
    }
}

pub fn oximeter_error_handler<E: ufmt::uDebug>(d: &max3010x::Error<E>) {
    match d {
        max3010x::Error::I2C(_e) => {
            println!("{:?}", _e);

            println!("I2c error");
        }
        max3010x::Error::InvalidArguments => {
            println!("Invalid arguments");
        }
    }
}
// #[macro_export]
// macro_rules! print {
//     ($($t:tt)*) => {
//         interrupt::free(
//             |cs| {
//                 if let Some(console) = CONSOLE.borrow(cs).borrow_mut().as_mut() {
//                     let _ = ufmt::uwrite!(console, $($t)*);
//                 }
//             },
//         )
//     };
// }

// // fn entry(&mut Lcd)
// #[macro_export]
// macro_rules! println {
//     ($($t:tt)*) => {
//         interrupt::free(
//             |cs| {
//                 if let Some(console) = CONSOLE.borrow(cs).borrow_mut().as_mut() {
//                     let _ = ufmt::uwriteln!(console, $($t)*);
//                 }
//             },
//         )
//     };
// }

// fn put_console(console: Console) {
//     interrupt::free(|cs| {
//         *CONSOLE.borrow(cs).borrow_mut() = Some(console);
//     })
// }
