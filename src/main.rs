#![no_std]
#![no_main]

use core::fmt::Write;
use defmt::{info, error, warn};
use embassy_executor::Spawner;
use embassy_stm32::gpio::{Level, Output, Speed};
use embassy_stm32::i2c::{Config as I2cConfig, I2c};
use embassy_stm32::usart::{Config as UartConfig, Uart};
use embassy_stm32::{bind_interrupts, peripherals, usart, i2c};
use embassy_time::{Duration, Timer};
use heapless::String;
use {defmt_rtt as _, panic_probe as _};

bind_interrupts!(struct Irqs {
    USART1 => usart::InterruptHandler<peripherals::USART1>;
    I2C1_EV => i2c::EventInterruptHandler<peripherals::I2C1>;
    I2C1_ER => i2c::ErrorInterruptHandler<peripherals::I2C1>;
});

const LCD_ADDRESSES: [u8; 4] = [0x27, 0x3F, 0x20, 0x38];
const LCD_CLEARDISPLAY: u8 = 0x01;
const LCD_RETURNHOME: u8 = 0x02;
const LCD_ENTRYMODESET: u8 = 0x04;
const LCD_DISPLAYCONTROL: u8 = 0x08;
const LCD_FUNCTIONSET: u8 = 0x20;
const LCD_SETDDRAMADDR: u8 = 0x80;

const LCD_ENTRYLEFT: u8 = 0x02;
const LCD_ENTRYSHIFTDECREMENT: u8 = 0x00;
const LCD_DISPLAYON: u8 = 0x04;
const LCD_CURSOROFF: u8 = 0x00;
const LCD_BLINKOFF: u8 = 0x00;
const LCD_4BITMODE: u8 = 0x00;
const LCD_2LINE: u8 = 0x08;
const LCD_5X8DOTS: u8 = 0x00;

const RS: u8 = 0x01;
const EN: u8 = 0x04;
const BACKLIGHT: u8 = 0x08;

static mut LED_STATE: bool = false;
static mut BT_CONNECTED: bool = false;
static mut COUNTER: u32 = 0;
static mut LAST_BT_MESSAGE: [u8; 16] = [0; 16];
static mut LAST_MESSAGE_LEN: usize = 0;
static mut NEW_MESSAGE_FLAG: bool = false;

static mut GPS_LAT: f64 = -1.2921;
static mut GPS_LON: f64 = 36.8219;
static mut GPS_ELV: f64 = 1795.0;
static mut GPS_POINT_COUNT: u32 = 0;

fn matches_ignore_case(command: &str, pattern: &str) -> bool {
    if command.len() != pattern.len() {
        return false;
    }
    command.bytes().zip(pattern.bytes()).all(|(c1, c2)| {
        c1.to_ascii_lowercase() == c2.to_ascii_lowercase()
    })
}

fn get_led_state() -> bool {
    unsafe { LED_STATE }
}

fn set_led_state(state: bool) {
    unsafe { LED_STATE = state; }
}

fn get_bt_connected() -> bool {
    unsafe { BT_CONNECTED }
}

fn set_bt_connected(connected: bool) {
    unsafe { BT_CONNECTED = connected; }
}

fn get_counter() -> u32 {
    unsafe { COUNTER }
}

fn increment_counter() {
    unsafe { 
        COUNTER += 1;
        if COUNTER > 999 {
            COUNTER = 0;
        }
    }
}

fn get_last_message() -> &'static str {
    unsafe {
        if LAST_MESSAGE_LEN > 0 {
            core::str::from_utf8(&LAST_BT_MESSAGE[..LAST_MESSAGE_LEN]).unwrap_or("Invalid")
        } else {
            "NoCmd"
        }
    }
}

fn update_last_message(msg: &str) {
    unsafe {
        let bytes = msg.as_bytes();
        let len = core::cmp::min(bytes.len(), LAST_BT_MESSAGE.len());
        LAST_BT_MESSAGE[..len].copy_from_slice(&bytes[..len]);
        if len < LAST_BT_MESSAGE.len() {
            LAST_BT_MESSAGE[len..].fill(0);
        }
        LAST_MESSAGE_LEN = len;
        NEW_MESSAGE_FLAG = true;
    }
}

fn check_new_message() -> bool {
    unsafe {
        if NEW_MESSAGE_FLAG {
            NEW_MESSAGE_FLAG = false;
            true
        } else {
            false
        }
    }
}

fn get_next_gps_point() -> (f64, f64, f64) {
    unsafe {
        GPS_POINT_COUNT += 1;
        let variation = (GPS_POINT_COUNT as f64 * 0.00005) % 0.0005;
        GPS_LAT += variation;
        GPS_LON += variation * 1.2;
        GPS_ELV += (GPS_POINT_COUNT as f64 * 0.3) % 2.0 - 1.0;
        (GPS_LAT, GPS_LON, GPS_ELV)
    }
}

struct LcdI2c<'a> {
    i2c: I2c<'a, peripherals::I2C1>,
    address: u8,
    backlight_state: u8,
}

impl<'a> LcdI2c<'a> {
    fn new(mut i2c: I2c<'a, peripherals::I2C1>) -> Result<Self, &'static str> {
        let mut found_address = None;
        cortex_m::asm::delay(8_000_000);
        
        for &addr in &LCD_ADDRESSES {
            info!("Trying LCD address 0x{:02X}", addr);
            if i2c.blocking_write(addr, &[0x00]).is_ok() {
                found_address = Some(addr);
                info!("Found LCD at address 0x{:02X}", addr);
                break;
            }
            cortex_m::asm::delay(800_000);
        }
        
        let address = found_address.ok_or("No LCD found")?;
        
        let mut lcd = LcdI2c {
            i2c,
            address,
            backlight_state: BACKLIGHT,
        };
        
        for attempt in 0..3 {
            info!("LCD init attempt {}", attempt + 1);
            if lcd.init().is_ok() {
                info!("LCD initialized successfully");
                return Ok(lcd);
            }
            cortex_m::asm::delay(8_000_000);
        }
        
        Err("LCD init failed after 3 attempts")
    }
    
    fn init(&mut self) -> Result<(), &'static str> {
        cortex_m::asm::delay(12_000_000);
        self.write_raw(BACKLIGHT)?;
        cortex_m::asm::delay(800_000);
        
        for i in 0..3 {
            self.write_raw(0x30 | BACKLIGHT)?;
            self.pulse_enable_raw(0x30 | BACKLIGHT)?;
            match i {
                0 => cortex_m::asm::delay(3_200_000),
                _ => cortex_m::asm::delay(800_000),
            }
        }
        
        self.write_raw(0x20 | BACKLIGHT)?;
        self.pulse_enable_raw(0x20 | BACKLIGHT)?;
        cortex_m::asm::delay(800_000);
        
        self.send_command(LCD_FUNCTIONSET | LCD_4BITMODE | LCD_2LINE | LCD_5X8DOTS)?;
        self.send_command(LCD_DISPLAYCONTROL | 0x00)?;
        self.send_command(LCD_CLEARDISPLAY)?;
        self.send_command(LCD_ENTRYMODESET | LCD_ENTRYLEFT | LCD_ENTRYSHIFTDECREMENT)?;
        self.send_command(LCD_DISPLAYCONTROL | LCD_DISPLAYON | LCD_CURSOROFF | LCD_BLINKOFF)?;
        
        Ok(())
    }
    
    fn write_raw(&mut self, data: u8) -> Result<(), &'static str> {
        self.i2c.blocking_write(self.address, &[data])
            .map_err(|_| "I2C write failed")
    }
    
    fn pulse_enable_raw(&mut self, data: u8) -> Result<(), &'static str> {
        self.write_raw(data | EN)?;
        cortex_m::asm::delay(800);
        self.write_raw(data & !EN)?;
        cortex_m::asm::delay(4000);
        Ok(())
    }
    
    fn send_command(&mut self, cmd: u8) -> Result<(), &'static str> {
        let high = (cmd & 0xF0) | self.backlight_state;
        self.write_raw(high)?;
        self.pulse_enable_raw(high)?;
        
        let low = ((cmd << 4) & 0xF0) | self.backlight_state;
        self.write_raw(low)?;
        self.pulse_enable_raw(low)?;
        
        match cmd {
            LCD_CLEARDISPLAY | LCD_RETURNHOME => cortex_m::asm::delay(120_000),
            _ => cortex_m::asm::delay(3200),
        }
        Ok(())
    }
    
    fn send_data(&mut self, data: u8) -> Result<(), &'static str> {
        let high = (data & 0xF0) | self.backlight_state | RS;
        self.write_raw(high)?;
        self.pulse_enable_raw(high)?;
        
        let low = ((data << 4) & 0xF0) | self.backlight_state | RS;
        self.write_raw(low)?;
        self.pulse_enable_raw(low)?;
        
        cortex_m::asm::delay(3200);
        Ok(())
    }
    
    fn clear(&mut self) -> Result<(), &'static str> {
        self.send_command(LCD_CLEARDISPLAY)?;
        cortex_m::asm::delay(120_000);
        Ok(())
    }
    
    fn set_cursor(&mut self, col: u8, row: u8) -> Result<(), &'static str> {
        let row_offsets = [0x00, 0x40];
        if row < 2 && col < 16 {
            let pos = col + row_offsets[row as usize];
            self.send_command(LCD_SETDDRAMADDR | pos)?;
        }
        Ok(())
    }
    
    fn print(&mut self, text: &str) -> Result<(), &'static str> {
        for byte in text.bytes() {
            if byte.is_ascii_graphic() || byte == b' ' {
                self.send_data(byte)?;
            }
        }
        Ok(())
    }
    
    fn print_at(&mut self, col: u8, row: u8, text: &str) -> Result<(), &'static str> {
        self.set_cursor(col, row)?;
        self.print(text)
    }
}

async fn blink_led(led: &mut Output<'_, peripherals::PC13>, count: u8, on_ms: u64, off_ms: u64) {
    for _ in 0..count {
        led.set_low();
        Timer::after(Duration::from_millis(on_ms)).await;
        led.set_high();
        Timer::after(Duration::from_millis(off_ms)).await;
    }
}

#[embassy_executor::main]
async fn main(spawner: Spawner) -> ! {
    info!("Starting STM32F411 with LCD and Bluetooth");
    
    let p = embassy_stm32::init(Default::default());
    let mut led = Output::new(p.PC13, Level::High, Speed::Low);
    
    blink_led(&mut led, 3, 200, 200).await;
    
    let i2c_config = I2cConfig::default();
    let i2c = I2c::new(
        p.I2C1, p.PB6, p.PB7, Irqs,
        embassy_stm32::dma::NoDma, embassy_stm32::dma::NoDma,
        embassy_stm32::time::Hertz(100_000), i2c_config,
    );
    
    let lcd_result = LcdI2c::new(i2c);
    let mut lcd = match lcd_result {
        Ok(mut l) => {
            blink_led(&mut led, 2, 300, 100).await;
            if l.clear().is_ok() {
                Timer::after(Duration::from_millis(100)).await;
                let _ = l.print_at(0, 0, "STM32 Ready!");
                let _ = l.print_at(0, 1, "Starting BT...");
                blink_led(&mut led, 1, 500, 100).await;
            }
            l
        },
        Err(e) => {
            error!("LCD init failed: {}", e);
            loop {
                for _ in 0..5 {
                    led.set_low();
                    Timer::after(Duration::from_millis(100)).await;
                    led.set_high();
                    Timer::after(Duration::from_millis(100)).await;
                }
                Timer::after(Duration::from_secs(2)).await;
            }
        }
    };
    
    let mut uart_config = UartConfig::default();
    uart_config.baudrate = 9600;
    
    let uart = Uart::new(
        p.USART1, p.PA10, p.PA9, Irqs,
        embassy_stm32::dma::NoDma, embassy_stm32::dma::NoDma,
        uart_config,
    ).unwrap();
    
    spawner.spawn(bluetooth_task(uart)).unwrap();
    spawner.spawn(led_control_task(led)).unwrap();
    
    Timer::after(Duration::from_secs(2)).await;
    
    loop {
        let bt_status = get_bt_connected();
        let led_status = get_led_state();
        let counter = get_counter();
        
        if check_new_message() || counter % 3 == 0 {
            let message = get_last_message();
            
            if lcd.clear().is_ok() {
                Timer::after(Duration::from_millis(5)).await;
                
                let mut line1 = String::<16>::new();
                write!(line1, "BT:{} LED:{} {:03}", 
                       if bt_status { "Y" } else { "N" }, 
                       if led_status { "Y" } else { "N" },
                       counter % 1000).ok();
                
                let mut line2 = String::<16>::new();
                let msg_display = if message.len() > 13 { &message[..13] } else { message };
                write!(line2, "{:13}", msg_display).ok();
                
                let _ = lcd.print_at(0, 0, &line1);
                let _ = lcd.print_at(0, 1, &line2);
            }
        }
        
        increment_counter();
        Timer::after(Duration::from_secs(1)).await;
    }
}

#[embassy_executor::task]
async fn bluetooth_task(mut uart: Uart<'static, peripherals::USART1>) {
    info!("Bluetooth task started");
    
    Timer::after(Duration::from_secs(1)).await;
    
    uart.blocking_write(b"AT\r\n").ok();
    Timer::after(Duration::from_millis(500)).await;
    uart.blocking_write(b"AT+NAMEBlackPill\r\n").ok();
    Timer::after(Duration::from_millis(500)).await;
    uart.blocking_write(b"AT+PIN1234\r\n").ok();
    Timer::after(Duration::from_millis(500)).await;
    
    info!("HC-06 configured");
    set_bt_connected(true);
    
    let mut rx_buffer = [0u8; 64];
    let mut rx_index = 0;
    let mut last_activity = embassy_time::Instant::now();
    
    loop {
        match uart.nb_read() {
            Ok(byte) => {
                last_activity = embassy_time::Instant::now();
                set_bt_connected(true);
                
                match byte {
                    b'\r' | b'\n' => {
                        if rx_index > 0 {
                            if let Ok(command) = core::str::from_utf8(&rx_buffer[..rx_index]) {
                                let trimmed = command.trim();
                                if !trimmed.is_empty() {
                                    info!("RX: '{}'", trimmed);
                                    let response = process_command(trimmed);
                                    Timer::after(Duration::from_millis(100)).await;
                                    if uart.blocking_write(response.as_bytes()).is_ok() {
                                        uart.blocking_write(b"\r\n").ok();
                                        uart.blocking_flush().ok();
                                        info!("TX: '{}'", response.as_str());
                                    }
                                }
                            }
                            rx_buffer.fill(0);
                            rx_index = 0;
                        }
                    },
                    0x08 | 0x7F => {
                        if rx_index > 0 {
                            rx_index -= 1;
                            rx_buffer[rx_index] = 0;
                        }
                    },
                    b' '..=b'~' => {
                        if rx_index < rx_buffer.len() - 1 {
                            rx_buffer[rx_index] = byte;
                            rx_index += 1;
                        } else {
                            if let Ok(command) = core::str::from_utf8(&rx_buffer[..rx_index]) {
                                let trimmed = command.trim();
                                if !trimmed.is_empty() {
                                    info!("RX (full): '{}'", trimmed);
                                    let response = process_command(trimmed);
                                    Timer::after(Duration::from_millis(100)).await;
                                    uart.blocking_write(response.as_bytes()).ok();
                                    uart.blocking_write(b"\r\n").ok();
                                    uart.blocking_flush().ok();
                                }
                            }
                            rx_buffer.fill(0);
                            rx_index = 0;
                        }
                    },
                    _ => {}
                }
                
                Timer::after(Duration::from_millis(10)).await;
            }
            Err(_) => {
                if rx_index > 0 && last_activity.elapsed() > Duration::from_millis(100) {
                    if let Ok(command) = core::str::from_utf8(&rx_buffer[..rx_index]) {
                        let trimmed = command.trim();
                        if !trimmed.is_empty() {
                            info!("RX (partial): '{}'", trimmed);
                            let response = process_command(trimmed);
                            Timer::after(Duration::from_millis(100)).await;
                            uart.blocking_write(response.as_bytes()).ok();
                            uart.blocking_write(b"\r\n").ok();
                            uart.blocking_flush().ok();
                        }
                    }
                    rx_buffer.fill(0);
                    rx_index = 0;
                }
                
                if last_activity.elapsed() > Duration::from_secs(30) && get_bt_connected() {
                    set_bt_connected(false);
                    warn!("BT timeout");
                }
                
                Timer::after(Duration::from_millis(50)).await;
            }
        }
    }
}

fn process_command(text: &str) -> String<128> {
    let mut response = String::new();
    
    update_last_message(text);
    
    if matches_ignore_case(text, "h") || matches_ignore_case(text, "1") {
        set_led_state(true);
        write!(response, "LED:ON").ok();
    }
    else if matches_ignore_case(text, "l") || matches_ignore_case(text, "0") {
        set_led_state(false);
        write!(response, "LED:OFF").ok();
    }
    else if matches_ignore_case(text, "t") {
        let new_state = !get_led_state();
        set_led_state(new_state);
        if new_state {
            write!(response, "LED:ON").ok();
        } else {
            write!(response, "LED:OFF").ok();
        }
    }
    else if matches_ignore_case(text, "s") {
        write!(response, "LED:{},CNT:{}", 
               if get_led_state() { "ON" } else { "OFF" },
               get_counter()).ok();
    }
    else if matches_ignore_case(text, "p") {
        let (lat, lon, elv) = get_next_gps_point();
        write!(response, "LAT:{:.8},LON:{:.8},ELV:{:.3},ACC:0.014", 
               lat, lon, elv).ok();
    }
    else if matches_ignore_case(text, "?") {
        write!(response, "Commands:h/l/t/s/p").ok();
    }
    else {
        write!(response, "ERR:Unknown").ok();
    }
    
    response
}

#[embassy_executor::task]
async fn led_control_task(mut led: Output<'static, peripherals::PC13>) {
    loop {
        if get_led_state() {
            led.set_low();
        } else {
            led.set_high();
        }
        Timer::after(Duration::from_millis(50)).await;
    }
}