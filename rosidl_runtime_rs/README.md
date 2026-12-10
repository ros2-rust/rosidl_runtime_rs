# Common types and traits for ROS 2 messages in Rust

ROS 2 is a popular open source robotics framework, used in a variety of fields (self-driving cars, drones, humanoid robots, etc.). `rosidl_runtime_rs` is a library that is mainly used by generated code for ROS 2 messages.

Please see the docs in the [`ros2_rust` repo](https://github.com/ros2-rust/ros2_rust).

## Buffer-backed messages

Generated `msg::buffer`, `srv::buffer`, and `action::buffer` representations
use `Buffer<T>` storage. This crate provides `Buffer<T>`, `Sequence<T>` for
native message fields, and bindings to the `rosidl_buffer` C helpers.
Ordinary message representations retain CPU fields. `Buffer::as_slice()` borrows CPU storage;
`to_vec()` copies backend data to the host. Services and actions materialize
accelerator fields on the CPU before serialization.

The build script reads the installed C headers: the native sequence layout
follows `rosidl_runtime_c`, and the buffer representations are compiled when
`rosidl_buffer/c_helpers.h` declares the helpers that report errors by return
code. On a ROS distribution without them the runtime uses CPU sequences and
does not link `rosidl_buffer`.
