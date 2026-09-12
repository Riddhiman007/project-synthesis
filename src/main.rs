#![no_std]
#![no_main]
#![feature(abi_avr_interrupt)]

use core::cell::RefCell;
use avr_device::interrupt;
use panic_halt as _;
use ufmt::{ uwriteln};
use millis::{millis, millis_init};
use crate::sensor::Sensor;
mod millis;
mod sensor;

const LCD_ADDRESS:u8 = 0x27;
/// alpha = 224/256
const NUMERATOR_ALPHA: u8 = 224;
/// 256 - NUMERATOR_ALPHA
const ONE_MINUS_NUMERATOR_ALPHA: u8 = 32;
type Console = arduino_hal::hal::usart::Usart0<arduino_hal::DefaultClock>;
static CONSOLE: interrupt::Mutex<RefCell<Option<Console>>> =
    interrupt::Mutex::new(RefCell::new(None));

    #[arduino_hal::entry]
    fn main()->! {
        let dp = arduino_hal::Peripherals::take().unwrap();
        let pins = arduino_hal::pins!(dp);
        let mut serial = arduino_hal::default_serial!(dp, pins, 57600);
        put_console(serial);
        let mut d8 = pins.d8.into_output();
        let mut d9 = pins.d9.into_output();
        d8.set_high();
        d9.set_high();


        millis_init(dp.TC0);
        unsafe {
            avr_device::interrupt::enable();
        }
        let  i2c = arduino_hal::i2c::I2c::new(dp.TWI, pins.a4.into_pull_up_input(), pins.a5.into_pull_up_input(), 50000);
        let i2c_ref = RefCell::new(i2c);

            let mut delay = arduino_hal::Delay::new();
        let mut lcd_i2c = embedded_hal_bus::i2c::RefCellDevice::new(&i2c_ref);
        let mut lcd = lcd_lcm1602_i2c::sync_lcd::Lcd::new(&mut lcd_i2c, &mut delay)
            .with_address(LCD_ADDRESS)
            .with_cursor_on(true) // no visible cursos
            .with_rows(2) // two rows
            .init().unwrap();
        lcd.set_cursor(1, 0);
        ufmt::uwrite!(&mut lcd, "aparna");



        let mut sensor_calc = Sensor::init();

        let mut sensor = max3010x::Max3010x::new_max30102(embedded_hal_bus::i2c::RefCellDevice::new(&i2c_ref));
        let res = sensor.get_revision_id().inspect_err(oximeter_error_handler).unwrap();
        let mut oximeter = sensor.into_oximeter().unwrap();
        oximeter.clear_fifo();
        println!( "{}", res);
        oximeter.set_pulse_amplitude(max3010x::Led::All , 200);
        oximeter.set_adc_range(max3010x::AdcRange::Fs16k);
        oximeter.set_sampling_rate(max3010x::SamplingRate::Sps50);
        oximeter.set_pulse_width(max3010x::LedPulseWidth::Pw411);
            let mut data = [0u32;2];

        loop {
            let prev_data = data.clone();
            oximeter.read_fifo(&mut data).inspect_err(oximeter_error_handler).expect("Failed to read data");
           let value = (data[0] * 224
               + 32* prev_data[0])
               /256;
            println!( "red: {}", value);


            arduino_hal::delay_ms(10);
        }
    }


fn oximeter_error_handler<E:ufmt::uDebug>(d:&max3010x::Error<E>){
    match d {
      max3010x::Error::I2C(_e) =>{
          println!( "{:?}", _e);

          println!("I2c error");}
    max3010x::Error::InvalidArguments=>{println!( "Invalid arguments");}
    }
}
#[macro_export]
macro_rules! print {
    ($($t:tt)*) => {
        interrupt::free(
            |cs| {
                if let Some(console) = CONSOLE.borrow(cs).borrow_mut().as_mut() {
                    let _ = ufmt::uwrite!(console, $($t)*);
                }
            },
        )
    };
}

#[macro_export]
macro_rules! println {
    ($($t:tt)*) => {
        interrupt::free(
            |cs| {
                if let Some(console) = CONSOLE.borrow(cs).borrow_mut().as_mut() {
                    let _ = ufmt::uwriteln!(console, $($t)*);
                }
            },
        )
    };
}

fn put_console(console: Console) {
    interrupt::free(|cs| {
        *CONSOLE.borrow(cs).borrow_mut() = Some(console);
    })
}
