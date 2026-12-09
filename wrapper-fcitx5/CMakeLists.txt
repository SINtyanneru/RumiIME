cmake_minimum_required(VERSION 3.16)
project(rumiime VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

find_package(Fcitx5Core REQUIRED)
find_package(Fcitx5Utils REQUIRED)
include(GNUInstallDirs)

add_library(rumiime MODULE
	src/rumiime.cpp
	src/core_process.cpp
)
target_link_libraries(rumiime PRIVATE Fcitx5::Core Fcitx5::Utils)
set_target_properties(rumiime PROPERTIES PREFIX "")

install(TARGETS rumiime DESTINATION ${CMAKE_INSTALL_LIBDIR}/fcitx5)
install(FILES data/rumiime-addon.conf
	DESTINATION ${CMAKE_INSTALL_DATADIR}/fcitx5/addon
	RENAME rumiime.conf)
install(FILES data/rumiime.conf
	DESTINATION ${CMAKE_INSTALL_DATADIR}/fcitx5/inputmethod)
