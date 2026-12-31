# LED Wall Control — OBS plugin module (C++ Qt shim + Rust staticlib).
# Skeleton adapted from obsproject/obs-plugintemplate (ARCH §3.1):
# the MODULE library is the shim; all logic lives in the Rust staticlib
# (crates/plugin), built by cargo and linked here. Buildspec dependency
# pins (OBS 33.0.3 / obs-deps / Qt >= 6.10) are fetched per buildspec.json
# by the template bootstrap in CI; local dev follows the template wiki.
cmake_minimum_required(VERSION 3.28...3.30)
project(ledwall-control VERSION 0.1.0 LANGUAGES CXX)

option(ENABLE_FRONTEND_API "Use obs-frontend-api for UI functionality" ON)
option(ENABLE_QT "Use Qt functionality" ON)

find_package(libobs REQUIRED)
find_package(obs-frontend-api REQUIRED)
find_package(Qt6 REQUIRED COMPONENTS Widgets Core)

# --- Rust staticlib (crates/plugin) built by cargo ---
find_program(CARGO_EXE cargo REQUIRED)
set(RUST_PROFILE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/target/$<IF:$<CONFIG:Debug>,debug,release>)
add_custom_command(
  OUTPUT ${RUST_PROFILE_DIR}/plugin.lib ${RUST_PROFILE_DIR}/libplugin.a
  COMMAND ${CARGO_EXE} build -p plugin $<IF:$<CONFIG:Debug>,,--release>
  WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}
  COMMENT "Building Rust staticlib (plugin crate)"
  VERBATIM)
add_custom_target(ledwall_rust DEPENDS ${RUST_PROFILE_DIR}/plugin.lib ${RUST_PROFILE_DIR}/libplugin.a)

add_library(ledwall-control MODULE
  src/plugin-main.cpp
  src/dock_windows.cpp
  src/forms/main.ui)
add_dependencies(ledwall-control ledwall_rust)

target_link_libraries(ledwall-control PRIVATE
  OBS::libobs
  OBS::obs-frontend-api
  Qt6::Core
  Qt6::Widgets
  ${RUST_PROFILE_DIR}/plugin.lib
  ${RUST_PROFILE_DIR}/libplugin.a)

set_target_properties(ledwall-control PROPERTIES
  OUTPUT_NAME ledwall-control
  AUTOMOC ON
  AUTOUIC ON
  AUTORCC ON
  AUTOUIC_SEARCH_PATHS "${CMAKE_CURRENT_SOURCE_DIR}/src/forms")
