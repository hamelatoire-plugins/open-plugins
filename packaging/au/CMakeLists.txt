# Wraps the CLAP build of a plugin as an Audio Unit (AUv2) for Logic, GarageBand and other
# AU-only hosts, using clap-wrapper. The CLAP is embedded in the .component, so the AU works
# without the CLAP being installed. Run through build.sh, which passes every value.
cmake_minimum_required(VERSION 3.21)
project(plugin-au LANGUAGES C CXX OBJC OBJCXX)

set(PLUGIN_CLAP "" CACHE FILEPATH "The universal .clap bundle to wrap")
set(PLUGIN_NAME "" CACHE STRING "The bundle name, as bundler.toml gives it")
set(PLUGIN_VERSION "" CACHE STRING "The plugin's version")
# The codes and the identifier identify the AU in saved projects: packaging.toml has them (ADR 0010).
set(PLUGIN_AU_TYPE "" CACHE STRING "aufx for an effect, aumi for a MIDI processor, aumu for an instrument")
set(PLUGIN_AU_MANUFACTURER "" CACHE STRING "The manufacturer code")
set(PLUGIN_AU_SUBTYPE "" CACHE STRING "The plugin's own code")
set(PLUGIN_AU_IDENTIFIER "" CACHE STRING "The bundle identifier")
foreach (value CLAP NAME VERSION AU_TYPE AU_MANUFACTURER AU_SUBTYPE AU_IDENTIFIER)
    if (PLUGIN_${value} STREQUAL "")
        message(FATAL_ERROR "PLUGIN_${value} is empty. Run scripts/plugin_installers.py, which sets it")
    endif()
endforeach()
if (NOT EXISTS "${PLUGIN_CLAP}")
    message(FATAL_ERROR "${PLUGIN_CLAP} doesn't exist")
endif()

# Apple's AudioUnitSDK uses C++17 (std::byte and class template argument deduction).
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# clap-wrapper downloads the CLAP SDK and Apple's AudioUnitSDK itself.
set(CLAP_WRAPPER_DOWNLOAD_DEPENDENCIES ON CACHE BOOL "" FORCE)

include(FetchContent)
FetchContent_Declare(clap-wrapper
    GIT_REPOSITORY https://github.com/free-audio/clap-wrapper.git
    GIT_TAG c3a2531a5e66572b4246fc64271e2103d0de37bb # v0.18.0
)
FetchContent_MakeAvailable(clap-wrapper)

# Every plugin's AU can have the same target name: clap-wrapper names its Cocoa classes, which must
# differ between plugins loaded in one host, after the CLAP ID.
add_library(plugin_auv2 MODULE)
target_add_auv2_wrapper(
    TARGET plugin_auv2
    OUTPUT_NAME "${PLUGIN_NAME}"
    BUNDLE_IDENTIFIER "${PLUGIN_AU_IDENTIFIER}"
    BUNDLE_VERSION "${PLUGIN_VERSION}"

    INSTRUMENT_TYPE "${PLUGIN_AU_TYPE}"
    MANUFACTURER_NAME "Hamelatoire"
    MANUFACTURER_CODE "${PLUGIN_AU_MANUFACTURER}"
    SUBTYPE_CODE "${PLUGIN_AU_SUBTYPE}"

    MACOS_EMBEDDED_CLAP_LOCATION "${PLUGIN_CLAP}"
)
