# Wraps the CLAP build of a plugin as an Audio Unit (AUv2) for Logic, GarageBand and other
# AU-only hosts, using clap-wrapper. The CLAP is embedded in the .component, so the AU works
# without the CLAP being installed. With an AUv3's values it can also build that. Run through
# build.sh and build-auv3.sh, which pass every value.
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
# Empty for a plugin without an AUv3.
set(PLUGIN_AUV3_SUBTYPE "" CACHE STRING "The AUv3's own code, never the AUv2's")
set(PLUGIN_AUV3_IDENTIFIER "" CACHE STRING "The AUv3 host app's bundle identifier")
set(PLUGIN_AUV3_ENTITLEMENTS "" CACHE FILEPATH "The AUv3 extension's entitlements; build-auv3.sh only")
if (NOT EXISTS "${PLUGIN_CLAP}")
    message(FATAL_ERROR "${PLUGIN_CLAP} doesn't exist")
endif()

# Apple's AudioUnitSDK uses C++17 (std::byte and class template argument deduction).
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# clap-wrapper downloads the CLAP SDK and Apple's AudioUnitSDK itself.
set(CLAP_WRAPPER_DOWNLOAD_DEPENDENCIES ON CACHE BOOL "" FORCE)

# A plugin with an AUv3 has both its Audio Units built from a patched clap-wrapper, and the others
# from the original (ADR 0015).
# - clap-wrapper-main-thread.patch makes the CLAP thread check answer for AppKit's main thread only.
# - clap-wrapper-stepped-values.patch keeps the value a host set, which auval checks: through a state
#   restore for a stepped or rounded parameter, and when the plugin's values were read before the
#   host's change had reached it.
# Each is applied once: a build folder that already holds it skips it.
set(patches "")
if (NOT PLUGIN_AUV3_SUBTYPE STREQUAL "")
    set(folder "${CMAKE_CURRENT_SOURCE_DIR}/patches")
    set(patches
        PATCH_COMMAND sh -c "(git apply --reverse --check '${folder}/clap-wrapper-main-thread.patch' 2>/dev/null || git apply '${folder}/clap-wrapper-main-thread.patch') && (git apply --reverse --check '${folder}/clap-wrapper-stepped-values.patch' 2>/dev/null || git apply '${folder}/clap-wrapper-stepped-values.patch')"
        UPDATE_DISCONNECTED ON
    )
endif()

include(FetchContent)
FetchContent_Declare(clap-wrapper
    GIT_REPOSITORY https://github.com/free-audio/clap-wrapper.git
    GIT_TAG c3a2531a5e66572b4246fc64271e2103d0de37bb # v0.18.0
    ${patches}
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

# The AUv3: an app extension inside a small host app, for hosts that load only AUv3 and for
# sandboxed, out-of-process loading. clap-wrapper can only link an appex with the Xcode generator,
# so build-auv3.sh configures this file with -G Xcode and builds the app.
if (CMAKE_GENERATOR STREQUAL "Xcode")
    foreach (value AUV3_SUBTYPE AUV3_IDENTIFIER AUV3_ENTITLEMENTS)
        if (PLUGIN_${value} STREQUAL "")
            message(FATAL_ERROR "PLUGIN_${value} is empty. Run build-auv3.sh through scripts/plugin_installers.py")
        endif()
    endforeach()
    if (PLUGIN_AUV3_SUBTYPE STREQUAL PLUGIN_AU_SUBTYPE)
        message(FATAL_ERROR "The AUv3 needs a subtype of its own, or the system picks one of the two for every saved project")
    endif()

    add_executable(plugin_auv3)
    target_add_auv3_wrapper(
        TARGET plugin_auv3
        OUTPUT_NAME "${PLUGIN_NAME}"
        # The appex's identifier must be the host app's plus a suffix.
        BUNDLE_IDENTIFIER "${PLUGIN_AUV3_IDENTIFIER}.extension"
        BUNDLE_VERSION "${PLUGIN_VERSION}"

        INSTRUMENT_TYPE "${PLUGIN_AU_TYPE}"
        MANUFACTURER_NAME "Hamelatoire"
        MANUFACTURER_CODE "${PLUGIN_AU_MANUFACTURER}"
        SUBTYPE_CODE "${PLUGIN_AUV3_SUBTYPE}"

        ENTITLEMENTS "${PLUGIN_AUV3_ENTITLEMENTS}"
        MACOS_EMBEDDED_CLAP_LOCATION "${PLUGIN_CLAP}"
    )

    # The host app the system registers the extension from. Opening it once registers the AUv3; it
    # also plays the plugin on its own.
    add_executable(plugin_auv3_app)
    target_add_auv3_standalone_wrapper(
        TARGET plugin_auv3_app
        OUTPUT_NAME "${PLUGIN_NAME} AUv3"
        BUNDLE_IDENTIFIER "${PLUGIN_AUV3_IDENTIFIER}"
        BUNDLE_VERSION "${PLUGIN_VERSION}"
        AUV3_TARGET plugin_auv3
        AU_TYPE "${PLUGIN_AU_TYPE}"
        AU_SUBTYPE "${PLUGIN_AUV3_SUBTYPE}"
        AU_MANUFACTURER "${PLUGIN_AU_MANUFACTURER}"
    )
endif()
