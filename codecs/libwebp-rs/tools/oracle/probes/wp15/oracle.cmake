# WP15 oracle builds: upstream's `webpmux` (`examples/webpmux.c`) and
# `anim_diff` (`examples/anim_diff.c` with `anim_util.c` and `gifdec.c`),
# unmodified, linked against the C oracle libraries as `probes/wp15/webpmux`
# and `probes/wp15/anim_diff`.
#
# The reference configuration turns `WEBP_BUILD_WEBPMUX` and
# `WEBP_BUILD_ANIM_UTILS` off, so this fragment builds both C tools directly
# from the sources `examples/Makefile.am` lists. `anim_diff` is compiled
# without `HAVE_CONFIG_H` so it reads WebP input only and needs no giflib. The
# pinned headers come first in every include path.

function(wp15_tool target output)
  cmake_parse_arguments(TOOL "NO_CONFIG" "" "SOURCES;LIBRARIES" ${ARGN})
  add_executable(${target} ${TOOL_SOURCES})
  target_include_directories(${target} PRIVATE "${UPSTREAM}/src" "${UPSTREAM}"
                             "${CMAKE_BINARY_DIR}/libwebp/src")
  if(NOT TOOL_NO_CONFIG)
    target_compile_definitions(${target} PRIVATE ${UPSTREAM_DEFINITIONS})
  endif()
  target_link_libraries(${target} PRIVATE ${TOOL_LIBRARIES})
  set_target_properties(${target} PROPERTIES
    OUTPUT_NAME ${output}
    RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/probes/wp15")
endfunction()

set(wp15_webpmux_sources "${UPSTREAM}/examples/webpmux.c")
set(wp15_anim_diff_sources
    "${UPSTREAM}/examples/anim_diff.c"
    "${UPSTREAM}/examples/anim_util.c"
    "${UPSTREAM}/examples/gifdec.c")

wp15_tool(wp15_webpmux webpmux SOURCES ${wp15_webpmux_sources}
          LIBRARIES exampleutil imageioutil libwebpmux webp)
wp15_tool(wp15_anim_diff anim_diff NO_CONFIG SOURCES ${wp15_anim_diff_sources}
          LIBRARIES exampleutil imagedec imageenc imageioutil webpdemux webp)
list(APPEND ALL_PROBES wp15_webpmux wp15_anim_diff)
