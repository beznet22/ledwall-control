# LED Wall Control — OBS plugin module (C++ Qt shim + Rust staticlib).
# Skeleton adapted from obsproject/obs-plugintemplate (ARCH §3.1):
# the MODULE library is the shim; all logic lives in the Rust staticlib
# (crates/plugin), built by cargo and linked here. Buildspec dependency
# pins (OBS 33.0.3 / obs-deps / Qt >= 6.10) are fetched per buildspec.json
# by the template bootstrap in CI; local dev follows the template wiki.
cmake_minimum_required(VERSION 3.28)
project(ledwall-control VERSION 0.1.0 LANGUAGES CXX)

option(ENABLE_FRONTEND_API "Use obs-frontend-api for UI functionality" ON)
option(ENABLE_QT "Use Qt functionality" ON)

find_package(libobs REQUIRED)
find_package(obs-frontend-api REQUIRED)
find_package(Qt6 REQUIRED COMPONENTS Widgets Core)

# --- Rust staticlib (crates/plugin) built by cargo ---
find_program(CARGO_EXE cargo REQUIRED)
set(RUST_PROFILE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/target/$<IF:$<CONFIG:Debug>,debug,release>)
if(WIN32)
  set(RUST_LIB ${RUST_PROFILE_DIR}/plugin.lib)
else()
  set(RUST_LIB ${RUST_PROFILE_DIR}/libplugin.a)
endif()
file(GLOB_RECURSE RUST_SOURCES
  ${CMAKE_CURRENT_SOURCE_DIR}/crates/plugin/src/*.rs
  ${CMAKE_CURRENT_SOURCE_DIR}/crates/core/src/*.rs
  ${CMAKE_CURRENT_SOURCE_DIR}/crates/protokit/src/*.rs
  ${CMAKE_CURRENT_SOURCE_DIR}/crates/plugin/Cargo.toml
  ${CMAKE_CURRENT_SOURCE_DIR}/crates/core/Cargo.toml)
add_custom_command(
  OUTPUT ${RUST_LIB}
  COMMAND ${CARGO_EXE} build -p plugin $<IF:$<CONFIG:Debug>,,--release>
  WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}
  DEPENDS ${RUST_SOURCES}
  COMMENT "Building Rust staticlib (plugin crate)"
  VERBATIM)
add_custom_target(ledwall_rust DEPENDS ${RUST_LIB})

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
  ${RUST_LIB})

if(WIN32)
  # Rust std sys imports (winsock + NT native file APIs) pulled in by
  # std::fs usage in the core.
  target_link_libraries(ledwall-control PRIVATE Ws2_32 ntdll kernel32 synchronization)
endif()

set_target_properties(ledwall-control PROPERTIES
  OUTPUT_NAME ledwall-control
  AUTOMOC ON
  AUTOUIC ON
  AUTORCC ON
  AUTOUIC_SEARCH_PATHS "${CMAKE_CURRENT_SOURCE_DIR}/src/forms")
