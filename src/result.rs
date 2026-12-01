// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use core::ops::{ControlFlow, FromResidual, Residual};
use core::{num::NonZeroU32, ops::Try};

use alloc::fmt;
use num_enum::{IntoPrimitive, TryFromPrimitive};

pub type Result<T> = core::result::Result<T, ErrorCode>;

#[derive(Copy, Clone, PartialEq, Eq)]
#[repr(transparent)]
#[must_use = "result codes must be checked for failure"]
pub struct ResultCode(u32);

impl ResultCode {
    pub fn into_result(self) -> Result<()> {
        match NonZeroU32::new(self.0) {
            None => Ok(()),
            Some(ec) => Err(ErrorCode(ec)),
        }
    }

    pub fn and<T>(self, value: T) -> Result<T> {
        self.into_result().map(|_: ()| value)
    }

    pub fn and_then<T, F: FnOnce() -> T>(self, f: F) -> Result<T> {
        self.into_result().map(|_: ()| f())
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
#[repr(transparent)]
#[must_use = "error codes indicate failure that must be dealt with"]
pub struct ErrorCode(NonZeroU32);

impl ErrorCode {
    pub const unsafe fn new_unchecked(ec: u32) -> Self {
        unsafe { Self(NonZeroU32::new_unchecked(ec)) }
    }

    pub const fn new(level: Level, summary: Summary, module: Module, description: u32) -> Self {
        let result = ResultCode::new(level, summary, module, description);

        const SUCCESS: ResultCode = ResultCode::success();
        match result {
            SUCCESS => {
                panic!("Cannot construct a ErrorCode code that is a success in disguise")
            }
            ResultCode(ec) => unsafe { Self::new_unchecked(ec) },
        }
    }
}

impl FromResidual for ResultCode {
    fn from_residual(ec: ErrorCode) -> Self {
        Self(ec.0.into())
    }
}

impl Residual<()> for ErrorCode {
    type TryType = ResultCode;
}

impl Try for ResultCode {
    type Output = ();
    type Residual = ErrorCode;

    fn branch(self) -> ControlFlow<Self::Residual, Self::Output> {
        match NonZeroU32::new(self.0) {
            Some(ec) => ControlFlow::Break(ErrorCode(ec)),
            None => ControlFlow::Continue(()),
        }
    }

    fn from_output(_: Self::Output) -> Self {
        Self::success()
    }
}

impl From<u32> for ResultCode {
    fn from(code: u32) -> Self {
        Self(code)
    }
}

impl From<ErrorCode> for ResultCode {
    fn from(ec: ErrorCode) -> Self {
        Self(ec.0.into())
    }
}

// impl From<Result<()>> for ResultCode {
//     #[inline]
//     fn from(res: Result<()>) -> ResultCode {
//         match res {
//             Ok(()) => ResultCode::from_ok(()),
//             Err(e) => ResultCode::from_error(e),
//         }
//     }
// }

impl ResultCode {
    pub const fn new(level: Level, summary: Summary, module: Module, description: u32) -> Self {
        let level: u32 = level as u32;
        let summary: u32 = summary as u32;
        let module: u8 = module as u8;
        Self(level << 27 | summary << 21 | (module as u32) << 10 | (description & 0b11_1111_1111))
    }

    pub const fn success() -> Self {
        Self(0)
    }
}

pub trait ResultValue {
    fn value(&self) -> u32;

    fn is_err(&self) -> bool {
        self.value() != 0
    }

    fn is_ok(&self) -> bool {
        !self.is_err()
    }

    fn level(&self) -> ::core::result::Result<Level, u32> {
        Level::try_from((self.value() >> 27) & 0b1_1111)
    }

    fn summary(&self) -> ::core::result::Result<Summary, u32> {
        Summary::try_from((self.value() >> 21) & 0b11_1111)
    }

    fn module(&self) -> ::core::result::Result<Module, u8> {
        Module::try_from(((self.value() >> 10) & 0b1111_1111) as u8)
    }

    fn description(&self) -> ::core::result::Result<CommonDescription, u32> {
        CommonDescription::try_from(self.value() & 0b11_1111_1111)
    }
}

impl ResultValue for ResultCode {
    #[inline(always)]
    fn value(&self) -> u32 {
        self.0
    }
}

impl ResultValue for ErrorCode {
    #[inline(always)]
    fn value(&self) -> u32 {
        self.0.into()
    }

    fn is_err(&self) -> bool {
        true
    }

    fn is_ok(&self) -> bool {
        false
    }
}

macro_rules! result_value_dbg_fmt {
    ($rv_type: ty) => {
        impl fmt::Debug for $rv_type {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                if self.is_err() {
                    f.debug_struct(stringify!($rv_type))
                        .field("value", &self.value())
                        .field("level", result_value_dbg_fmt!(@ match self.level()))
                        .field("module", result_value_dbg_fmt!(@ match self.module()))
                        .field("summary", result_value_dbg_fmt!(@ match self.summary()))
                        .field("description", result_value_dbg_fmt!(@ match self.description()))
                        .finish()
                } else {
                    f.debug_struct(stringify!($rv_type))
                        .field("value", &self.value())
                        .field("level", &self.level())
                        .finish()
                }
            }
        }
    };
    (@ match $field:expr) => {
        match $field {
            Ok(ref known) => known,
            Err(ref unknown) => unknown,
        }
    };
}

result_value_dbg_fmt!(ResultCode);
result_value_dbg_fmt!(ErrorCode);

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (level, summary, module, description) = (
            self.level(),
            self.summary(),
            self.module(),
            self.description(),
        );
        let level: &dyn fmt::Debug = result_value_dbg_fmt!(@ match level);
        let summary: &dyn fmt::Debug = result_value_dbg_fmt!(@ match summary);
        let module: &dyn fmt::Debug = result_value_dbg_fmt!(@ match module);
        let description: &dyn fmt::Debug = result_value_dbg_fmt!(@ match description);

        write!(
            f,
            "0x{:08X} (level: {level:?}, summary: {summary:?}, module: {module:?}, description: {description:?})",
            self.value()
        )
    }
}

impl core::error::Error for ErrorCode {}

#[derive(Debug, Copy, Clone, PartialEq, Eq, IntoPrimitive, TryFromPrimitive)]
#[num_enum(error_type(name = u32, constructor = u32::from))]
#[repr(u32)]
pub enum Level {
    Success,
    Info,
    Status = 25,
    Temporary,
    Permanent,
    Usage,
    Reinitialize,
    Reset,
    Fatal,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, IntoPrimitive, TryFromPrimitive)]
#[num_enum(error_type(name = u32, constructor = u32::from))]
#[repr(u32)]
pub enum Summary {
    Success,
    Nop,
    WouldBlock,
    OutOfResource,
    NotFound,
    InvalidState,
    NotSupported,
    InvalidArgument,
    WrongArgument,
    Canceled,
    StatusChanged,
    Internal,
    InvalidResultValue = 63,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, IntoPrimitive, TryFromPrimitive)]
#[num_enum(error_type(name = u8, constructor = u8::from))]
#[repr(u8)]
pub enum Module {
    Common,
    Kernel,
    Util,
    FileServer,
    LoaderServer,
    Tcb,
    Os,
    Dbg,
    Dmnt,
    Pdn,
    Gsp,
    I2c,
    Gpio,
    Dd,
    Codec,
    Spi,
    Pxi,
    Fs,
    Di,
    Hid,
    Cam,
    Pi,
    Pm,
    PmLow,
    Fsi,
    Srv,
    Ndm,
    Nwm,
    Soc,
    Ldr,
    Acc,
    RomFs,
    Am,
    Hio,
    Updater,
    Mic,
    Fnd,
    Mp,
    Mpwl,
    Ac,
    Http,
    Dsp,
    Snd,
    Dlp,
    HioLow,
    Csnd,
    Ssl,
    AmLow,
    Nex,
    Friends,
    Rdt,
    Applet,
    Nim,
    Ptm,
    Midi,
    Mc,
    Swc,
    FatFs,
    Ngc,
    Card,
    CardNor,
    Sdmc,
    Boss,
    Dbm,
    Config,
    Ps,
    Cec,
    Ir,
    Uds,
    Pl,
    Cup,
    Gyroscope,
    Mcu,
    Ns,
    News,
    Ro,
    Gd,
    CardSpi,
    Ec,
    WebBrowser,
    Test,
    Enc,
    Pia,
    Act,
    VctL,
    Olv,
    Neia,
    Npns,
    Avd = 90,
    L2b,
    Mvd,
    Nfc,
    Uart,
    Spm,
    Qtm,
    Nfp,
    Application = 254,
    Invalid = 255,
}

pub trait Description {
    fn into_code(self) -> u32;
}

#[derive(Debug, IntoPrimitive, TryFromPrimitive)]
#[num_enum(error_type(name = u32, constructor = u32::from))]
#[repr(u32)]
pub enum CommonDescription {
    Success = 0,
    InvalidSection = 1000,
    TooLarge = 1001,
    NotAuthorized = 1002,
    AlreadyDone = 1003,
    InvalidSize = 1004,
    InvalidEnumValue = 1005,
    InvalidCombination = 1006,
    NoData = 1007,
    Busy = 1008,
    MisalignedAddress = 1009,
    MisalignedSize = 1010,
    OutOfMemory = 1011,
    NotImplemented = 1012,
    InvalidAddress = 1013,
    InvalidPointer = 1014,
    InvalidHandle = 1015,
    NotInitialized = 1016,
    AlreadyInitialized = 1017,
    NotFound = 1018,
    CancelRequested = 1019,
    AlreadyExists = 1020,
    OutOfRange = 1021,
    Timeout = 1022,
    InvalidResultValue = 1023,
}

impl Description for CommonDescription {
    fn into_code(self) -> u32 {
        self.into()
    }
}

pub const ERROR_OUT_OF_MEMORY: ErrorCode = ErrorCode::new(
    Level::Fatal,
    Summary::OutOfResource,
    Module::Application,
    CommonDescription::OutOfMemory as u32,
);
pub const ERROR_NOT_AUTHORIZED: ErrorCode = ErrorCode::new(
    Level::Fatal,
    Summary::Internal,
    Module::Application,
    CommonDescription::NotAuthorized as u32,
);

/// A null pointer was passed where a non-null pointer is required (`0xD8E007F6`).
pub const ERROR_INVALID_POINTER: ErrorCode = ErrorCode::new(
    Level::Permanent,
    Summary::InvalidArgument,
    Module::Kernel,
    CommonDescription::InvalidPointer as u32,
);

/// Address outside of permitted range (`0xE0E01BF5`).
pub const ERROR_INVALID_ADDRESS: ErrorCode = ErrorCode::new(
    Level::Usage,
    Summary::InvalidArgument,
    Module::Os,
    CommonDescription::InvalidAddress as u32,
);

/// Handle missing or not of the expected kind (`0xD9001BF7`).
pub const ERROR_INVALID_HANDLE: ErrorCode = ErrorCode::new(
    Level::Permanent,
    Summary::WrongArgument,
    Module::Os,
    CommonDescription::InvalidHandle as u32,
);

/// Some resource was initialized twice.
pub const ERROR_ALREADY_INITIALIZED: ErrorCode = ErrorCode::new(
    Level::Permanent,
    Summary::InvalidState,
    Module::Application,
    CommonDescription::AlreadyInitialized as u32,
);
