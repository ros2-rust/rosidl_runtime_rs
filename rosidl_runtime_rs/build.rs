cfg_if::cfg_if! {
    if #[cfg(not(feature="use_ros_shim"))] {
        use std::env;

        const AMENT_PREFIX_PATH: &str = "AMENT_PREFIX_PATH";

        fn get_env_var_or_abort(env_var: &'static str) -> String {
            if let Ok(value) = env::var(env_var) {
                value
            } else {
                panic!(
                    "{} environment variable not set - please source ROS 2 installation first.",
                    env_var
                );
            }
        }

        /// Compiles the probe that reports the layout of the installed C
        /// sequence structs, so that the tests can check `Sequence<T>` against
        /// this ROS installation instead of against a Rust recreation of those
        /// structs.
        #[cfg(feature = "abi_check")]
        fn compile_sequence_abi_probe(ament_prefix_path_list: &str) {
            let mut probe = cc::Build::new();
            for ament_prefix_path in env::split_paths(ament_prefix_path_list) {
                // Iron and later nest the headers of a package one level
                // deeper, so offer both conventions and let the compiler pick.
                let include_path = ament_prefix_path.join("include");
                probe.include(include_path.join("rosidl_runtime_c"));
                probe.include(include_path.join("builtin_interfaces"));
                probe.include(include_path);
            }
            probe
                .file("src/sequence_abi.c")
                .compile("rosidl_rs_sequence_abi");

            println!("cargo:rustc-cfg=has_c_abi_probe");
        }
    }
}

// The documentation shim selects its sequence ABI from the ROS distro;
// native builds inspect the installed headers.
const ROS_DISTRO: &str = "ROS_DISTRO";
const KNOWN_DISTROS: &[&str] = &["humble", "jazzy", "kilted", "lyrical", "rolling"];

fn get_ros_distro() -> String {
    std::env::var(ROS_DISTRO)
        .or_else(|_| {
            if std::env::var("CARGO_FEATURE_USE_ROS_SHIM").is_ok() {
                rustflags::from_env()
                    .find_map(|f| match f {
                        rustflags::Flag::Cfg { name, value } if name.as_str() == "ros_distro" => {
                            value
                        }
                        _ => None,
                    })
                    .ok_or_else(|| "Missing --cfg ros_distro in RUSTFLAGS".to_string())
            } else {
                Err(format!("Set {ROS_DISTRO} or use ROS shim"))
            }
        })
        .expect("Failed to determine ROS distro")
}

fn main() {
    println!(
        "cargo:rustc-check-cfg=cfg(ros_distro, values(\"{}\"))",
        KNOWN_DISTROS.join("\", \"")
    );
    let ros_distro = get_ros_distro();
    println!("cargo:rustc-cfg=ros_distro=\"{ros_distro}\"");
    println!("cargo:rustc-check-cfg=cfg(rosidl_buffer_abi)");
    // Set when the sequence ABI has buffers and `rosidl_buffer` ships the C helpers
    // that operate on them (`rosidl_buffer/c_helpers.h`).
    println!("cargo:rustc-check-cfg=cfg(rosidl_buffer_support)");
    println!("cargo:rerun-if-env-changed=AMENT_PREFIX_PATH");
    #[cfg(feature = "use_ros_shim")]
    let buffer_abi = !matches!(ros_distro.as_str(), "humble" | "jazzy" | "kilted");
    #[cfg(feature = "use_ros_shim")]
    let buffer_helpers = buffer_abi;
    println!("cargo:rerun-if-env-changed={ROS_DISTRO}");
    println!("cargo:rustc-check-cfg=cfg(has_c_abi_probe)");

    #[cfg(not(feature = "use_ros_shim"))]
    let buffer_abi;
    #[cfg(not(feature = "use_ros_shim"))]
    let buffer_helpers;
    #[cfg(not(feature = "use_ros_shim"))]
    {
        let ament_prefix_path_list = get_env_var_or_abort(AMENT_PREFIX_PATH);
        let header = env::split_paths(&ament_prefix_path_list)
            .flat_map(|prefix| {
                ["include/rosidl_runtime_c", "include"].map(|include| {
                    prefix
                        .join(include)
                        .join("rosidl_runtime_c/primitives_sequence.h")
                })
            })
            .find(|path| path.is_file())
            .expect("rosidl_runtime_c headers are missing");
        println!("cargo:rerun-if-changed={}", header.display());
        buffer_abi = std::fs::read_to_string(&header)
            .unwrap()
            .contains("is_rosidl_buffer");

        for ament_prefix_path in env::split_paths(&ament_prefix_path_list) {
            let library_path = ament_prefix_path.join("lib");
            println!("cargo:rustc-link-search=native={}", library_path.display());
        }

        #[cfg(feature = "abi_check")]
        compile_sequence_abi_probe(&ament_prefix_path_list);

        // The helpers that report failure by return code are newer than the buffer ABI.
        buffer_helpers = env::split_paths(&ament_prefix_path_list)
            .flat_map(|prefix| {
                ["include/rosidl_buffer", "include"]
                    .map(|include| prefix.join(include).join("rosidl_buffer/c_helpers.h"))
            })
            .find(|path| path.is_file())
            .is_some_and(|header| {
                println!("cargo:rerun-if-changed={}", header.display());
                std::fs::read_to_string(&header)
                    .unwrap()
                    .contains("rosidl_buffer_uint8_copy_to_cpu")
            });
    }
    if buffer_abi {
        println!("cargo:rustc-cfg=rosidl_buffer_abi");
    }
    if buffer_abi && buffer_helpers {
        println!("cargo:rustc-cfg=rosidl_buffer_support");
    }

    // Invalidate the built crate whenever this script changes
    println!("cargo:rerun-if-changed=build.rs");
}
