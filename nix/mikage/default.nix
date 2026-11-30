{
  lib,
  stdenv,
  fetchFromGitHub,
  cmake,
  ninja,
  pkg-config,
  unstableGitUpdater,

  boost,
  catch2,
  cryptopp,
  fmt,
  glslang,
  libunwind,
  libx11,
  range-v3,
  SDL2,
  spdlog,
  spirv-tools,
  tracy_0_11,
  vulkan-headers,
  vulkan-loader,
  xxhash,

  # Build the Tracy client with profiling enabled (`-o enable_profiler=True` upstream)
  enableProfiler ? false,
}:

let
  # Mikage requires the Tracy client library (`Tracy::TracyClient`), which nixpkgs' `tracy`
  # (the profiler GUI) does not export with fiber support. Build just the client from the same source.
  tracy-client = stdenv.mkDerivation {
    pname = "tracy-client";
    inherit (tracy_0_11) version src patches;

    nativeBuildInputs = [
      cmake
      ninja
    ];

    cmakeFlags = [
      (lib.cmakeBool "TRACY_ENABLE" enableProfiler)
      (lib.cmakeBool "TRACY_FIBERS" true)
    ];
  };

  # Pinned via FetchContent in Mikage's top-level CMakeLists.txt
  teakra = fetchFromGitHub {
    owner = "mikage-emu";
    repo = "teakra";
    rev = "f99ce8b0c0400b6e20a566ca0a3483ffb4b4e95c";
    hash = "sha256-XOP13X6BJZCB2+IM9jRam55YI4m3YZBk/SvQNNmXRdc=";
  };
in
stdenv.mkDerivation (finalAttrs: {
  pname = "mikage";
  version = "0-unstable-2025-09-01";

  src = fetchFromGitHub {
    owner = "mikage-emu";
    repo = "mikage-dev";
    rev = "3e1952bf0cab6c02fa82814fde390a42111c4d49";
    hash = "sha256-XEE5U27+FzZUURn0hGoQehPsZ5KDgcyMqXYWMyWk+fo=";
  };

  patches = [
    # Make `--bootstrap_nand` work with a read-only immutable data directory
    ./writable-nand-titles.patch
    # Honor $XDG_{CONFIG,DATA,CACHE}_HOME and read aes_keys.txt from the data directory
    ./xdg-base-dirs.patch
    # Silence the direct stdout/stderr debug prints unless --enable_logging is passed
    ./quiet-without-logging.patch
    # Implement svcUnbindInterrupt, which GSP calls when an application exits
    ./unbind-interrupt.patch
  ];

  postPatch = ''
    # Look up the bundled NAND archives in our output if they are not found in XDG_DATA_DIRS
    substituteInPlace source/settings.cpp \
      --replace-fail '"/usr/share/mikage"' "\"$out/share/mikage\""

    # fmt >= 12 no longer provides `fmt::format` via <fmt/core.h>
    substituteInPlace source/framework/exceptions.hpp \
      --replace-fail '<fmt/core.h>' '<fmt/format.h>'

    # Fix build with GCC 16
    sed -i '1a #include <cstdint>' source/pica.hpp

    # Newer Boost no longer includes this transitively
    substituteInPlace source/processes/fs.cpp \
      --replace-fail '#include <framework/exceptions.hpp>' \
                     $'#include <framework/exceptions.hpp>\n#include <boost/core/demangle.hpp>'

    # Upstream only installs the NAND archives, not the emulator itself
    cat >> CMakeLists.txt <<EOF
    install(TARGETS mikage video_core 3dsx_to_cia)
    EOF
  '';

  nativeBuildInputs = [
    cmake
    ninja
    pkg-config
  ];

  buildInputs = [
    boost
    catch2
    cryptopp
    fmt
    glslang
    libunwind
    # Required by <SDL_syswm.h>
    libx11
    range-v3
    SDL2
    spdlog
    spirv-tools
    tracy-client
    vulkan-headers
    vulkan-loader
    xxhash
  ];

  cmakeFlags = [
    (lib.cmakeFeature "FETCHCONTENT_SOURCE_DIR_TEAKRA" "${teakra}")
    (lib.cmakeBool "FETCHCONTENT_FULLY_DISCONNECTED" true)
  ];

  passthru = {
    inherit tracy-client teakra;
    updateScript = unstableGitUpdater { };
  };

  meta = {
    description = "Nintendo 3DS emulator focused on low-level emulation";
    homepage = "https://github.com/mikage-emu/mikage-dev";
    # The repository does not declare a license
    license = lib.licenses.unfree;
    maintainers = with lib.maintainers; [ ];
    mainProgram = "mikage";
    platforms = lib.platforms.linux;
  };
})
