#![no_std]
#![no_main]
#![feature(abi_avr_interrupt)]

use core::cell::RefCell;

use panic_halt as _;
use ufmt::{ uwriteln};
use millis::{millis, millis_init};
use crate::sensor::Sensor;
mod millis;
mod sensor;

const LCD_ADDRESS:u8 = 0x27;
#[arduino_hal::entry]
fn main()->! {
    let dp = arduino_hal::Peripherals::take().unwrap();
    let pins = arduino_hal::pins!(dp);
    let mut d8 = pins.d8.into_output();
    let mut d9 = pins.d9.into_output();
    d8.set_high();
    d9.set_high();
    let mut serial = arduino_hal::default_serial!(dp, pins, 57600);
    uwriteln!(&mut serial, "Initiating device...");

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
    let res = sensor.get_revision_id().inspect_err(|d|{

        match d {
          max3010x::Error::I2C(_e) =>{
              ufmt::uwriteln!(&mut serial, "{:?}", _e);

              ufmt::uwriteln!(&mut serial,"I2c error");}
        max3010x::Error::InvalidArguments=>{ufmt::uwriteln!(&mut serial, "Invalid arguments");}
        }

        }).unwrap();
    let mut oximeter = sensor.into_oximeter().unwrap();
    oximeter.clear_fifo();
    ufmt::uwriteln!(&mut serial, "{}", res);
    oximeter.set_pulse_amplitude(max3010x::Led::All , 200);
    oximeter.set_adc_range(max3010x::AdcRange::Fs16k);
    oximeter.set_sampling_rate(max3010x::SamplingRate::Sps50);
    oximeter.set_pulse_width(max3010x::LedPulseWidth::Pw411);
    // let mut counter = 0;
    // oximeter.set_fifo_almost_full_level_interrupt()
    loop {
        // ufmt::uwriteln!(&mut serial , "help");
        // ufmt::uwriteln!(&mut serial, "millis: {}", millis());
        let mut data = [0u32;2];
        oximeter.read_fifo(&mut data);
        // sensor_calc.update(data[1], data[0]);
        ufmt::uwriteln!(&mut serial, "red: {} ir: {}", data[0], data[1]);

        // if data[1]>0{
        //  counter+=1;
        // }
        // if counter<=33{
        //     ufmt::uwriteln!(&mut serial, "num count: {}", counter);
        // }
        // ufmt::uwriteln!(&mut lcd, "hello");
        // let mut sample = [0;2];
        // match oximeter.read_fifo(&mut sample){
        //     Ok(d)=>{
        //         sensor.update(sample[0], sample[1]);
        //     },
        //     Err(err)=>{}
        // }
        // uwriteln!(&mut serial, "Spo2: {:?}%",sensor.spo2());
        // uwriteln!(&mut serial, "Heart rate: {:?} bpm", sensor.beat());
        arduino_hal::delay_ms(10);
    }
}
