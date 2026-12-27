# BESM-6 Hardcore (Rust)

Rust port of the minimal BESM-6 "Hardcore" emulator
([`EntityFX/besm6.hardcore`](https://github.com/EntityFX/besm6.hardcore)).

## Scope

Portable native OS Dubna emulator:

- **Architecture** - 48/50-bit words, mantissa/exponent, instruction codec,
  opcodes, flags/PSW, supervisor mode and memory faults.
- **Arithmetic** - ALU add/subtract/multiply/divide, shifts, normalize/round.
- **CPU** - processor state and supervisor control.
- **Execution** - fetch/decode/dispatch, memory/index/control/extracode and
  supervisor execution (guest vectors `0x140+opcode`, supervisor interrupts).
- **Memory** - 32K flat and 128K supervisor `MappedMemory` (RP/RZ, panel,
  control words, faults).
- **Timing** - deterministic `HardwareTimeline` and BESM-6 timing table.
- **Devices** - supervisor I/O controller (drums, disks, parallel console,
  serial multiplexer, card reader, АЦПУ printer, timer, interrupts) and
  GOST/KOI-7 encodings.
- **Native OS** - cold boot of OS Dubna, `.dub` card decks, operator dialogue
  and card-job execution.

Magnetic tapes (MG/ES-5017) are not ported yet.

## Usage

Bundled OS Dubna media live in `media/os-dubna/` and sample decks in `examples/`.

```sh
cargo build --release
cargo run --release -- examples/dhrystone-os.dub --limit 100000000 \
  --printer-out out.txt --media-dir media/os-dubna
```

Expected Dhrystone result in `out.txt`:

```text
ALL 18 CONTROL VALUES MATCH THE DHRYSTONE 2.1 SPEC
DHRYSTONE GUEST CPU SECONDS:       1.5000
DHRYSTONE GUEST DMIPS:     1.897173
```

### Overclock

`--overclock N` scales CPU speed by an integer factor while peripheral and
timer timing stay in reference nanoseconds. Default `1` is the reference
BESM-6 model; `2` halves the modeled per-instruction cost (250 ns -> 125 ns,
capped at 1 ns), so guest Dhrystone DMIPS roughly doubles:

```sh
cargo run --release -- examples/dhrystone-os.dub --limit 100000000 \
  --overclock 2 --printer-out out-overclock.txt --media-dir media/os-dubna
```

## Tests

```sh
cargo test
cargo test --release --test native_os_tests -- --ignored
```

No external crate dependencies. A Rust toolchain (`cargo`/`rustc`) is required;
on Windows a linker for the selected target must be available.

## License

MIT - see [LICENSE](LICENSE).
