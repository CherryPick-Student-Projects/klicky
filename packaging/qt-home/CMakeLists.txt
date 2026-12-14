cmake_minimum_required(VERSION 3.21)
project(klicky_home LANGUAGES CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
find_package(Qt6 6.4 REQUIRED COMPONENTS Quick QuickControls2 Multimedia)
qt_standard_project_setup()
qt_add_executable(klicky-home WIN32 main.cpp)
qt_add_qml_module(klicky-home URI KlickyHome VERSION 1.0 RESOURCE_PREFIX /
    QML_FILES Home.qml PreviewPlayer.qml)
qt_add_resources(klicky-home home PREFIX "/" FILES home-cover.png Nunito.ttf)
qt_add_resources(klicky-home previews PREFIX "/" FILES
    samples/eg-oreo.wav samples/eg-crystal-purple.wav
    samples/cherrymx-red-pbt.wav samples/cherrymx-brown-pbt.wav
    samples/cherrymx-blue-pbt.wav samples/cherrymx-black-pbt.wav
    samples/cherrymx-red-abs.wav samples/cherrymx-brown-abs.wav
    samples/cherrymx-blue-abs.wav samples/cherrymx-black-abs.wav)
qt_add_resources(klicky-home artwork PREFIX "/" BASE ../../assets/branding
    FILES ../../assets/branding/mascot-resting.png)
target_link_libraries(klicky-home PRIVATE Qt6::Quick Qt6::QuickControls2 Qt6::Multimedia)
install(FILES ../../LICENSE NUNITO-OFL.txt DESTINATION share/licenses/klicky-home)
install(TARGETS klicky-home RUNTIME DESTINATION bin)
