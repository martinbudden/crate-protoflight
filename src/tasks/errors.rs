#[allow(unused)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TaskInitError {
    BoardInitError,
    GyroPidSpawnFailed,
    MotorMixerSpawnFailed,
    RxSpawnFailed,

    GyroPidWatchCountTooLow,
    ImuIntegralWatchCountTooLow,
    RxWatchCountTooLow,
    RxStatusWatchCountTooLow,
    FailsafeControlsWatchCountTooLow,
    SetpointWatchCountTooLow,
    AutopilotWatchCountTooLow,

    ConfigPublisherFailed,
    ConfigSubscriberFailed,

    FastConfigPublisherFailed,
    FastConfigSubscriberFailed,

    BatteryPublisherFailed,
    BatterySubscriberFailed,

    BarometerPublisherFailed,
    BarometerSubscriberFailed,

    FailsafePublisherFailed,
    FailsafeSubscriberFailed,

    GpsPublisherFailed,
    GpsSubscriberFailed,

    MagnetometerPublisherFailed,
    MagnetometerSubscriberFailed,

    OpticalFlowPublisherFailed,
    OpticalFlowSubscriberFailed,

    RangefinderPublisherFailed,
    RangefinderSubscriberFailed,

    RxInitFailed,
    SdCardVolumeNotAvailable,
    OpenBlackboxDirectoryFailed,
    OpenBlackboxLogFailed,
}

impl TaskInitError {
    #[allow(unused)]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BoardInitError => "BoardInitError",

            Self::GyroPidSpawnFailed => "GyroPidSpawnFailed",
            Self::MotorMixerSpawnFailed => "MotorMixerSpawnFailed",
            Self::RxSpawnFailed => "RxSpawnFailed",

            Self::GyroPidWatchCountTooLow => "GyroPidWatchCountTooLow",
            Self::ImuIntegralWatchCountTooLow => "ImuIntegralWatchCountTooLow",
            Self::RxWatchCountTooLow => "RxWatchCountTooLow",
            Self::RxStatusWatchCountTooLow => "RxStatusWatchCountTooLow",
            Self::FailsafeControlsWatchCountTooLow => "FailsafeControlsWatchCountTooLow",
            Self::SetpointWatchCountTooLow => "SetpointWatchCountTooLow",
            Self::AutopilotWatchCountTooLow => "AutopilotWatchCountTooLow",

            Self::ConfigPublisherFailed => "ConfigPublisherFailed",
            Self::ConfigSubscriberFailed => "ConfigSubscriberFailed",

            Self::FastConfigPublisherFailed => "FastConfigPublisherFailed",
            Self::FastConfigSubscriberFailed => "FastConfigSubscriberFailed",

            Self::BatteryPublisherFailed => "BatteryPublisherFailed",
            Self::BatterySubscriberFailed => "BatterySubscriberFailed",

            Self::BarometerPublisherFailed => "BarometerPublisherFailed",
            Self::BarometerSubscriberFailed => "BarometerSubscriberFailed",

            Self::FailsafePublisherFailed => "FailsafePublisherFailed",
            Self::FailsafeSubscriberFailed => "FailsafeSubscriberFailed",

            Self::GpsPublisherFailed => "GpsPublisherFailed",
            Self::GpsSubscriberFailed => "GpsSubscriberFailed",

            Self::MagnetometerPublisherFailed => "MagnetometerPublisherFailed",
            Self::MagnetometerSubscriberFailed => "MagnetometerSubscriberFailed",

            Self::OpticalFlowPublisherFailed => "OpticalFlowPublisherFailed",
            Self::OpticalFlowSubscriberFailed => "OpticalFlowSubscriberFailed",

            Self::RangefinderPublisherFailed => "RangefinderPublisherFailed",
            Self::RangefinderSubscriberFailed => "RangefinderSubscriberFailed",

            Self::RxInitFailed => "RxInitFailed",

            Self::SdCardVolumeNotAvailable => "SdCardVolumeNotAvailable",
            Self::OpenBlackboxDirectoryFailed => "OpenBlackboxDirectoryFailed",
            Self::OpenBlackboxLogFailed => "OpenBlackboxLogFailed",
        }
    }
}
