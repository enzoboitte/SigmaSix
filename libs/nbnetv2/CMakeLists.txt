add_library(nbnetv2 STATIC
  src/Network.cpp
  src/UdpSocket.cpp
)
add_library(nbnetv2::nbnetv2 ALIAS nbnetv2)

target_include_directories(nbnetv2
  PUBLIC
    ${CMAKE_CURRENT_SOURCE_DIR}/include
)
target_compile_features(nbnetv2 PUBLIC cxx_std_17)

if(WIN32)
  target_link_libraries(nbnetv2 PRIVATE ws2_32)
endif()

if(BUILD_TESTING)
  add_executable(nbnetv2_tests tests/PacketTests.cpp)
  target_link_libraries(nbnetv2_tests PRIVATE nbnetv2::nbnetv2)
  target_include_directories(nbnetv2_tests PRIVATE
    ${PROJECT_SOURCE_DIR}/src
    ${PROJECT_BINARY_DIR}/include
  )
  add_test(NAME nbnetv2_tests COMMAND nbnetv2_tests)
endif()
