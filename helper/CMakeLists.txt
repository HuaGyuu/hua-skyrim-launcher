cmake_minimum_required(VERSION 3.24)

project(hua_launch_helper VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

# Keep the helper independent of the Visual C++ redistributable. The USVFS
# runtime itself still needs the VC++ runtime that ships with Skyrim / Windows.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")

set(USVFS_SDK "${CMAKE_CURRENT_SOURCE_DIR}/../third_party/usvfs-sdk")

add_executable(hua_launch_helper src/main.cpp)

target_include_directories(hua_launch_helper PRIVATE "${USVFS_SDK}/include")
target_link_directories(hua_launch_helper PRIVATE "${USVFS_SDK}/lib")
target_link_libraries(hua_launch_helper PRIVATE usvfs_x64)
target_compile_definitions(hua_launch_helper PRIVATE
  UNICODE
  _UNICODE
  NOMINMAX
  WIN32_LEAN_AND_MEAN
)

if(MSVC)
  target_compile_options(hua_launch_helper PRIVATE /W4 /permissive- /utf-8)
endif()

set_target_properties(hua_launch_helper PROPERTIES
  RUNTIME_OUTPUT_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/bin"
  RUNTIME_OUTPUT_DIRECTORY_RELEASE "${CMAKE_CURRENT_SOURCE_DIR}/bin"
  RUNTIME_OUTPUT_DIRECTORY_DEBUG "${CMAKE_CURRENT_SOURCE_DIR}/bin"
)
