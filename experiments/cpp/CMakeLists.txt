cmake_minimum_required(VERSION 3.20)
project(pvhello LANGUAGES C CXX)
add_executable(pvhello main.cpp)
target_compile_options(pvhello PRIVATE -Wall -Wextra -fno-exceptions -fno-rtti)
target_compile_definitions(pvhello PRIVATE PV_RUN="${PV_RUN}" PV_GIT="${PV_GIT}"
    PV_BUILD="${PV_BUILD}" PV_BASELINE=${PV_BASELINE} PV_SECONDS=${PV_SECONDS} PV_LINK=${PV_LINK} PV_CAPTURE=${PV_CAPTURE})
if(PV_LINK)
    target_link_options(pvhello PRIVATE -Wl,--wrap=sceKernelExitGame)
endif()
target_link_libraries(pvhello PRIVATE pspgum pspgu pspdebug pspdisplay pspge psppower pspctrl m)
# Use the same minimal SFO fields as the PSPLink bootstrap. In this SDK
# create_pbp_file otherwise emits an empty APP_VER and a malformed EFAWARE key.
set(sfo "${CMAKE_CURRENT_BINARY_DIR}/PARAM.SFO")
add_custom_command(TARGET pvhello POST_BUILD
    COMMAND "${PSPDEV}/bin/mksfoex" -d MEMSIZE=1 "FarCraft PSP Probe" "${sfo}" VERBATIM)
create_pbp_file(TARGET pvhello SFO_PATH "${sfo}" BUILD_PRX)
