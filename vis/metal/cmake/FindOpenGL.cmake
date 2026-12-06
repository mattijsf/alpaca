# SPDX-License-Identifier: GPL-3.0-or-later
# Provides OpenGL::GL pointing at Alpaca's native Metal GL-67 header shim
# so unmodified third_party/projectm cross-compiles cleanly for iOS and macOS.

set(OpenGL_FOUND TRUE)
set(OPENGL_FOUND TRUE)
set(OPENGL_INCLUDE_DIR "${CMAKE_CURRENT_LIST_DIR}/../include")
set(OPENGL_LIBRARIES "")

if(NOT TARGET OpenGL::GL)
    add_library(OpenGL::GL INTERFACE IMPORTED)
    set_target_properties(OpenGL::GL PROPERTIES
        INTERFACE_INCLUDE_DIRECTORIES "${OPENGL_INCLUDE_DIR}"
    )
endif()
