# Tasks

Protoflight has three realtime tasks (`gyro_pid`, `motor_mixer`, and `rx`) and a varying number of other background tasks,
depending on the configuration.

Protoflight uses the [embassy](https://embassy.dev/book/) framework for task scheduling, task synchronization and inter-task
messaging. (Embassy derives its name from **Emb**edded **async.)

Embassy has cooperative scheduling within an executor, and pre-emptive scheduling between executors.

Protoflight uses two embassy executors, and three distinct "execution contexts.":

1. Executor A (Core 1 - The "Hot" Core): A dedicated executor running only `gyro_pid`.
2. Executor B (Core 0 - The "Main" Core): The standard Embassy executor.
3. Interrupt Context (Core 0): This is for the high-speed logic for the `motor_mixer` and `rx` tasks.

Note: The `motor_mixer` task runs in sync with the `gyro_pid` task. On each loop of the task it updates the RPM notch filters parameters,
but it only outputs to the motors at typically 1kHz.

| Core   | Context              | Tasks                                           | Priority   |
| ------ | -------------------- | ----------------------------------------------- | ---------- |
| Core 1 | Dedicated Executor   | `gyro_pid` (8kHz)                               | Real-time  |
| Core 0 | Interrupt Executor   | `motor_mixer` (8kHz*)<br> `rx` (~50Hz to 500Hz) | Real-time  |
| Core 0 | Main Thread Executor | `autopilot` (~500Hz)<br>Other tasks (< 100Hz )  | Background |

Each task has an data context defined by a `struct`, so the `gyro_pid` task has `struct GyroPidContext` and so on.
Data contexts are private to each task.

Tasks communicate with each other through Embassy's intercommunication data areas (IDAs) `signal`, `channel`, `watch`, and `pubsub`.
IDAs are guarded by synchronization primitives (eg mutexes and critical sections), so that only one task can access an IDA at a time.
The synchronization primitive `CriticalSectionRawMutex` is used so that tasks can execute on different CPU cores without interfering with each other.

The `embassy-sync` crate provides the following structures to facilitate asynchronous communication and data sharing between tasks.

| Primitive       | Multi-receiver | Consume on read    | Behavior                                                                                   |
| --------------- | -------------- | ------------------ | ------------------------------------------------------------------------------------------ |
| `Signal`        | No             | Yes                | Single-slot notification optimized for exactly one consumer.                               |
| `Channel`       | Yes (MPMC)     | Yes                | A queue where each message is received by exactly one consumer.                            |
| `Watch`         | Yes            | No                 | Single-slot notification broadcast to multiple receivers.                                  |
| `PubSubChannel` | Yes            | No (waits for all) | Broadcasts a stream of events; producers wait until all active receivers copy the message. |

Protoflight uses them in the following way:

| IDA                            | Type     | Message                | Max Subscribers | Sending task(s) | Receiving Task(s)             |
| ------------------------------ | -------- | ---------------------- | --------------- | --------------- | ----------------------------- |
| `MOTOR_MIXER_SIGNAL`           | `Signal` | `MotorMixerMessage`    | 1               | gyro/pid        | motor mixer                   |
| `GPS_YAW_HEADING_SIGNAL`       | `Signal` | `GpsYawHeadingMessage` | 1               | gps             | gyro/pid                      |
| `IMU_INTEGRAL_SIGNAL`          | `Signal` | `ImuIntegralMessage`   | 1               | gyro/pid        | autopilot                     |
| `KALMAN_ACC_BIAS_SIGNAL`       | `Signal` | `KalmanAccBiasMessage` | 1               | autopilot       | gyro/pid                      |
| `RX_WATCH`                     | `Watch`  | `RxMessage`            | 2               | rx              | gyro/pid, autopilot           |
| `RX_STATUS_WATCH`              | `Watch`  | `RxStatusMessage`      | 1               | rx              | failsafe                      |
| `FAILSAFE_WATCH`               | `Watch`  | `FailsafeMessage`      | 1               | failsafe        | rx                            |
| `gyro/pid_WATCH`               | `Watch`  | `GyroPidMessage`       | 3               | gyro/pid        | blackbox, osd, autopilot      |
| `SETPOINT_WATCH`               | `Watch`  | `SetpointMessage`      | 3               | gyro/pid        | blackbox, osd                 |
| `AUTOPILOT_WATCH`              | `Watch`  | `RxMessage`            | 1               | autopilot       | rx                            |
| `FAST_CONFIG_PUB_SUB_CHANNEL`  | `PubSub` | `FastConfigItem`       | 1               | msp, rx         | gyro/pid                      |
| `CONFIG_PUB_SUB_CHANNEL`       | `PubSub` | `ConfigItem`           | 8               | msp, rx         | all except gyro/pid           |
| `BAROMETER_PUB_SUB_CHANNEL`    | `PubSub` | `BarometerMessage`     | 4               | barometer       | autopilot, msp, osd           |
| `GPS_PUB_SUB_CHANNEL`          | `PubSub` | `GpsMessage`           | 4               | gps             | autopilot, blackbox, msp, osd |
| `OPTICAL_FLOW_PUB_SUB_CHANNEL` | `PubSub` | `OpticalFlowMessage`   | 4               | optical flow    | autopilot, msp, osd           |
| `RANGEFINDER_PUB_SUB_CHANNEL`  | `PubSub` | `RangefinderMessage`   | 4               | rangefinder     | autopilot, msp, osd           |
| `FAILSAFE_PUB_SUB_CHANNEL`     | `PubSub` | `FailsafeMessage`      | 3               | failsafe        | rx, autopilot                 |

`FastConfigItem` and `ConfigItem` are normally sent by the `msp` task, but can also be sent by the `rx` task for in-flight adjustments.

## Failsafe

1. RX task publishes radio link status and the timestamp of the last valid frame.
2. Failsafe task monitors radio status, runs `FailsafeHandler`, and publishes failsafe state and any required failsafe RC controls.
3. RX task consumes the failsafe output and decides whether to publish normal radio controls or failsafe-generated controls.
4. `GYRO_PID` task is completely unaware of failsafe. It simply receives RC controls.
