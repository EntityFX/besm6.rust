//! BESM-6 architecture primitives.

pub mod constants;
pub mod extracode;
pub mod flags;
pub mod instruction;
pub mod mantissa_exponent;
pub mod memory_faults;
pub mod memory_word50;
pub mod opcode;
pub mod supervisor_types;
pub mod traits;
pub mod word48;

pub use constants::Constants;
pub use extracode::ExtracodeRouting;
pub use flags::{
    ControlUnitFlags, ControlUnitStatus, ProcessorProfile, RFlags, SupervisorMode,
};
pub use instruction::{DecodedInstruction, InstructionCodec, InstructionFormat};
pub use mantissa_exponent::MantissaExponent;
pub use memory_faults::{
    MemoryAccessKind, MemoryAddressKind, MemoryControlException, MemoryFault, MemoryFaultSource,
    MemoryProtectionException, MemoryRequestAddress, ResolvedMemoryAddress,
};
pub use memory_word50::MemoryWord50;
pub use opcode::{opcode_family, Opcode, OpcodeFamily};
pub use supervisor_types::SupervisorSnapshot;
pub use traits::{
    IAlu, IMemory, IMappedSupervisorMemory, IRegisterOps, IRegisters, ISupervisorControl,
    ISupervisorIo, ISupervisorMemory,
};
pub use word48::Word48;
