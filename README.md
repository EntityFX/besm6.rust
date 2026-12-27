# BESM-6 Hardcore (Rust)

Rust port of the core of the minimal BESM-6 "Hardcore" emulator
([`EntityFX/besm6.hardcore`](https://github.com/EntityFX/besm6.hardcore)).

## Scope

Ported core:

- **Architecture** — 48/50-bit words, mantissa/exponent, instruction codec,
  opcodes, flags/PSW, supervisor mode and memory faults.
- **Arithmetic** — ALU add/subtract/multiply/divide, shifts, normalize/round.
- **CPU** — processor state and supervisor control.
- **Execution** — fetch/decode/dispatch, memory/index/control/extracode and
  supervisor execution (guest vectors `0x140+opcode`, supervisor interrupts).
- **Memory** — 32K flat and 128K supervisor `MappedMemory` (RP/RZ, panel,
  control words, faults).
- **Timing** — deterministic `HardwareTimeline` and BESM-6 timing table.

Not yet ported: peripheral devices (`SupervisorIoController`), OS Dubna boot
and card loading, console session and CLI.

## Build and test

```sh
cargo build --release
cargo test
```

No external crate dependencies. A Rust toolchain (`cargo`/`rustc`) is required;
on Windows a linker for the selected target must be available.

## License

MIT — see [LICENSE](LICENSE).
