# STM32F411CEU6 Black Pill - LCD & Bluetooth Control System

## Project Overview
This project implements an embedded system using the STM32F411 Black Pill microcontroller with:
- **16x2 I2C LCD Display** for status monitoring
- **HC-06 Bluetooth Module** for wireless control
- **LED Control** with multiple control methods
- **Mock GPS Data** generation for testing
- **Real-time Status Display**

## Hardware Requirements

### Components
- STM32F411CE Black Pill development board
- 16x2 I2C LCD display (PCF8574 backpack)
- HC-06 Bluetooth module
- USB to UART converter (for programming)
- Breadboard and jumper wires
- 3.3V/5V power supply

### Pin Connections

| STM32F411 | Peripheral | Connection |
|-----------|------------|------------|
| PC13      | LED        | Built-in LED |
| PB6       | I2C1 SCL   | LCD SCL |
| PB7       | I2C1 SDA   | LCD SDA |
| PA9       | USART1 TX  | HC-06 RX |
| PA10      | USART1 RX  | HC-06 TX |
| 3.3V      | Power      | HC-06/LCD VCC |
| GND       | Ground     | HC-06/LCD GND |

## Software Setup

### Prerequisites
- Rust installed with `rustup`
- `cargo-binutils` for ELF file handling
- STM32CubeProgrammer
- Appropriate Rust targets:
  ```bash
  rustup target add thumbv7em-none-eabihf
  ```

### Building the Project
```bash
# Debug build
cargo build

# Release build (recommended)
cargo build --release
```

### Uploading the Firmware

#### Method 1: DFU Mode (Boot Button)
1. **Enter DFU Mode:**
   - Hold the BOOT button
   - Press and release the RESET button
   - Release the BOOT button

2. **Prepare ELF File:**
   ```bash
   # Navigate to build output
   cd target/thumbv7em-none-eabihf/release/
   cp your_project_name main.elf
   ```

3. **Upload via STM32CubeProgrammer:**
   - Open STM32CubeProgrammer
   - Select DFU mode
   - Connect to the device
   - Load the `main.elf` file
   - Program the device

#### Method 2: USART1 Programming
1. **Connect USB to UART:**
   - Connect converter TX to PA10 (RX)
   - Connect converter RX to PA9 (TX)
   - Connect GND to GND

2. **Upload via STM32CubeProgrammer:**
   - Select UART mode in programmer
   - Choose correct COM port
   - Set baud rate to 115200
   - Load and program the `main.elf` file

## Bluetooth Commands

The system responds to these simple commands:

| Command | Function | Response |
|---------|----------|----------|
| `h` or `1` | Turn LED ON | `LED:ON` |
| `l` or `0` | Turn LED OFF | `LED:OFF` |
| `t` | Toggle LED | `LED:ON/OFF` |
| `s` | Get Status | `LED:STATE,CNT:XXX` |
| `p` | Get GPS Data | `LAT:XX.XXXX,LON:XX.XXXX,ELV:XXX.XXX` |
| `?` | Help | `Commands:h/l/t/s/p` |

## LCD Display Information

The LCD shows real-time status:

**Line 1:** `BT:Y LED:Y 123`
- BT: Bluetooth connection status (Y/N)
- LED: Current LED state (Y/N)
- 123: Running counter (0-999)

**Line 2:** Last received command (truncated to 13 chars)

## System Features

### Bluetooth Communication
- **Baud Rate:** 9600
- **Module:** HC-06 configured as:
  - Name: "BlackPill"
  - PIN: "1234"
- **Automatic reconnection detection**
- **Command timeout handling**

### LCD Support
- **Auto-detection** of common I2C addresses (0x27, 0x3F, 0x20, 0x38)
- **4-bit mode** operation
- **Backlight control**
- **Error recovery** with multiple initialization attempts

### Mock GPS Data
- **Starting coordinates:** Nairobi, Kenya (-1.2921, 36.8219)
- **Elevation:** ~1795 meters
- **Simulated movement** with small variations
- **Format:** Decimal degrees with 8 decimal places

## Troubleshooting

### Common Issues

1. **LCD Not Detected**
   - Check I2C address with I2C scanner
   - Verify 5V power to LCD
   - Check SDA/SCL connections

2. **Bluetooth Not Responding**
   - Verify HC-06 is in AT mode (if configuring)
   - Check baud rate (9600)
   - Ensure proper TX/RX crossover

3. **Programming Failures**
   - Ensure proper DFU mode entry sequence
   - Check USB drivers for DFU mode
   - Verify STM32CubeProgrammer settings

### Debug Features
- Built-in LED blinks during initialization
- Error messages via defmt/RTT
- Status indicators on LCD
- Command echo via Bluetooth

## Project Structure
```
src/
├── main.rs          # Main application logic
├── Cargo.toml       # Dependencies and configuration
└── build.rs         # Build configuration

target/
└── thumbv7em-none-eabihf/
    └── release/
        └── main.elf # Compiled binary for flashing
```

## Dependencies
- `embassy-stm32` - Hardware abstraction
- `defmt` - Debug formatting
- `heapless` - No-std collections
- `panic-probe` - Panic handler
