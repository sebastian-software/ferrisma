# Injected through CMAKE_PROJECT_libavif_INCLUDE for ComplianceWarden validation.
# Reuses the existing Rust library overlay without modifying vendored upstream
# sources or existing CMake helpers, then attaches upstream src/compliance.cc
# and the pinned gpac/ComplianceWarden C++ verifier sources from build/.
include("${CMAKE_CURRENT_LIST_DIR}/local-dependencies.cmake")

enable_language(CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

function(libavif_rs_add_executable_map target)
    if(APPLE)
        target_link_options(${target} PRIVATE "LINKER:-map,$<TARGET_FILE:${target}>.map")
    else()
        target_link_options(${target} PRIVATE "LINKER:-Map,$<TARGET_FILE:${target}>.map,--cref")
    endif()
endfunction()

function(libavif_rs_enable_compliance_warden)
    if(NOT LIBAVIF_RS_COMPLIANCE_WARDEN_SOURCE_DIR)
        message(FATAL_ERROR "LIBAVIF_RS_COMPLIANCE_WARDEN_SOURCE_DIR must be set")
    endif()
    set(_cw_root "${LIBAVIF_RS_COMPLIANCE_WARDEN_SOURCE_DIR}")
    if(NOT EXISTS "${_cw_root}/src/utils/box_reader_impl.h" OR NOT EXISTS "${_cw_root}/src/cw_version.cpp")
        message(FATAL_ERROR "Prepared ComplianceWarden source tree is incomplete: ${_cw_root}")
    endif()
    set(_compliance_cc "${CMAKE_CURRENT_SOURCE_DIR}/src/compliance.cc")
    if(NOT EXISTS "${_compliance_cc}")
        message(FATAL_ERROR "Missing upstream compliance bridge: ${_compliance_cc}")
    endif()

    # Compile upstream src/compliance.cc alongside rust_archive_anchor.c inside
    # avif_obj while keeping every core C libavif translation unit replaced by
    # the Rust static archive (LIBAVIF_RS_ARCHIVE).
    target_sources(avif_obj PRIVATE "${_compliance_cc}")
    target_compile_definitions(avif_obj PUBLIC AVIF_ENABLE_COMPLIANCE_WARDEN)
    target_compile_definitions(avif PUBLIC AVIF_ENABLE_COMPLIANCE_WARDEN)
    target_include_directories(avif_obj PRIVATE "${_cw_root}/src/utils")

    # Exact library translation units from upstream/libavif/CMakeLists.txt under
    # AVIF_ENABLE_COMPLIANCE_WARDEN (excluding src/app/cw.cpp, whose standalone
    # CLI main() is replaced by src/compliance.cc's avifIsCompliant() entry point).
    set(_cw_library_sources
        "${_cw_root}/src/app/options.cpp"
        "${_cw_root}/src/app/report_std.cpp"
        "${_cw_root}/src/app/report_json.cpp"
        "${_cw_root}/src/utils/common_boxes.cpp"
        "${_cw_root}/src/utils/tools.cpp"
        "${_cw_root}/src/utils/av1_utils.cpp"
        "${_cw_root}/src/utils/isobmff_utils.cpp"
        "${_cw_root}/src/utils/isobmff_derivations.cpp"
        "${_cw_root}/src/utils/spec_utils.cpp"
        "${_cw_root}/src/specs/av1_hdr10plus/av1_hdr10plus.cpp"
        "${_cw_root}/src/specs/avif/avif.cpp"
        "${_cw_root}/src/specs/avif/profiles.cpp"
        "${_cw_root}/src/specs/avif/utils.cpp"
        "${_cw_root}/src/specs/isobmff/isobmff.cpp"
        "${_cw_root}/src/specs/heif/heif.cpp"
        "${_cw_root}/src/specs/miaf/miaf.cpp"
        "${_cw_root}/src/specs/miaf/audio.cpp"
        "${_cw_root}/src/specs/miaf/brands.cpp"
        "${_cw_root}/src/specs/miaf/derivations.cpp"
        "${_cw_root}/src/specs/miaf/colours.cpp"
        "${_cw_root}/src/specs/miaf/num_pixels.cpp"
        "${_cw_root}/src/specs/miaf/profiles.cpp"
        "${_cw_root}/src/cw_version.cpp"
    )
    add_library(compliance_warden STATIC ${_cw_library_sources})
    target_include_directories(compliance_warden PUBLIC "${_cw_root}/src/utils")
    set_target_properties(
        compliance_warden
        PROPERTIES
            CXX_STANDARD 17
            CXX_STANDARD_REQUIRED ON
            POSITION_INDEPENDENT_CODE ON
    )
    target_link_libraries(avif PUBLIC compliance_warden)

    # Ensure C executables linking avif also link the C++ standard library.
    foreach(_c_exe avifenc avifdec aviftest avifyuv)
        if(TARGET ${_c_exe})
            set_target_properties(${_c_exe} PROPERTIES LINKER_LANGUAGE "CXX")
        endif()
    endforeach()

    if(LIBAVIF_RS_COMPLIANCE_WARDEN_HARNESS_DIR)
        set(_test_src "${LIBAVIF_RS_COMPLIANCE_WARDEN_HARNESS_DIR}/avif_compliance_warden_test.cc")
        if(EXISTS "${_test_src}" AND TARGET GTest::GTest AND TARGET GTest::Main AND TARGET aviftest_helpers)
            add_executable(avif_compliance_warden_test "${_test_src}")
            set_target_properties(
                avif_compliance_warden_test
                PROPERTIES
                    CXX_STANDARD 17
                    CXX_STANDARD_REQUIRED ON
                    RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/tests"
            )
            target_include_directories(
                avif_compliance_warden_test
                PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}/tests/gtest"
            )
            target_link_libraries(
                avif_compliance_warden_test
                PRIVATE aviftest_helpers avif_apps_internal avif_internal GTest::GTest GTest::Main
            )
            libavif_rs_add_executable_map(avif_compliance_warden_test)
        endif()

        set(_check_src "${LIBAVIF_RS_COMPLIANCE_WARDEN_HARNESS_DIR}/avif_compliance_warden_check.cc")
        if(EXISTS "${_check_src}" AND TARGET avif_apps)
            add_executable(avif_compliance_warden_check "${_check_src}")
            set_target_properties(
                avif_compliance_warden_check
                PROPERTIES
                    CXX_STANDARD 17
                    CXX_STANDARD_REQUIRED ON
                    RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}"
            )
            target_link_libraries(avif_compliance_warden_check PRIVATE avif_apps avif)
            libavif_rs_add_executable_map(avif_compliance_warden_check)
        endif()
    endif()

    message(
        STATUS
        "libavif-rs: enabled ComplianceWarden C++ verifier (src/compliance.cc + ${_cw_root})"
    )
endfunction()

cmake_language(DEFER CALL libavif_rs_enable_compliance_warden)
