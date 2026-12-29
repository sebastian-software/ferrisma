# WP14 oracle build: upstream's `anim_dump` (`examples/anim_dump.c` with
# `anim_util.c` and `gifdec.c`), unmodified, linked against the C oracle
# libraries as `probes/wp14/anim_dump`.
#
# Upstream's CMake builds `anim_dump` only with `WEBP_BUILD_ANIM_UTILS`, which
# the reference configuration turns off (and which needs giflib), so this
# fragment builds it directly from the sources `examples/Makefile.am` lists.
# The three sources are compiled without `HAVE_CONFIG_H` so the build reads
# WebP input only and needs no giflib on any host. The pinned headers come
# first in the include path so they win over any system libwebp.

set(wp14_anim_dump_sources
    "${UPSTREAM}/examples/anim_dump.c"
    "${UPSTREAM}/examples/anim_util.c"
    "${UPSTREAM}/examples/gifdec.c")

add_executable(wp14_anim_dump ${wp14_anim_dump_sources})
target_include_directories(wp14_anim_dump PRIVATE "${UPSTREAM}/src" "${UPSTREAM}")
target_link_libraries(wp14_anim_dump PRIVATE
                      exampleutil imagedec imageenc imageioutil webpdemux webp)
set_target_properties(wp14_anim_dump PROPERTIES
  OUTPUT_NAME anim_dump
  RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/probes/wp14")
list(APPEND ALL_PROBES wp14_anim_dump)
