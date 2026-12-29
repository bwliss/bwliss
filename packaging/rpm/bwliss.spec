Name:           bwliss
Version:        0.1.0
Release:        1%{?dist}
Summary:        Bwliss desktop components and KitWM Vulkan Wayland compositor

License:        MPL-2.0 AND GPL-3.0-or-later AND Apache-2.0 AND MIT AND BSD-3-Clause AND OFL-1.1
URL:            https://git.buwryy.net/bwliss/bwliss
Source0:        %{name}-%{version}.tar.xz

BuildRequires:  cmake
BuildRequires:  python3
BuildRequires:  gcc
BuildRequires:  gcc-c++
BuildRequires:  make
BuildRequires:  pam-devel
BuildRequires:  pkgconfig(gbm)
BuildRequires:  pkgconfig(libdrm)
BuildRequires:  pkgconfig(libinput)
BuildRequires:  pkgconfig(libseat)
BuildRequires:  pkgconfig(libudev)
BuildRequires:  pkgconfig(sdl3)
BuildRequires:  pkgconfig(wayland-client)
BuildRequires:  pkgconfig(wayland-protocols)
BuildRequires:  pkgconfig(wayland-server)
BuildRequires:  pkgconfig(xkbcommon)

%if 0%{?suse_version}
BuildRequires:  ninja
BuildRequires:  cargo
BuildRequires:  pkgconf-pkg-config
BuildRequires:  rust
BuildRequires:  vulkan-devel
%else
BuildRequires:  ninja-build
BuildRequires:  cargo
BuildRequires:  pkgconf-pkg-config
BuildRequires:  rust
BuildRequires:  vulkan-headers
%endif

%global debug_package %{nil}

%description
Source package for the individual Bwliss desktop and KitWM packages.

%package -n libsystematics
Summary:        System interaction shared library for Bwliss
License:        MIT

%description -n libsystematics
Shared C-ABI library, header, and pkg-config metadata for Bwliss system interactions.

%package -n libatomical
Summary:        Lock-free state, thread pool, timer engine, and SHM IPC library
License:        MIT

%description -n libatomical
Shared C-ABI library, header, and pkg-config metadata for Bwliss and KitWM IPC.

%package -n libglint
Summary:        Material 3 Expressive GPU UI and graphics library
License:        Apache-2.0 AND GPL-3.0-or-later AND OFL-1.1
Requires:       fontconfig
Requires:       libatomical = %{version}-%{release}
%if 0%{?suse_version}
Requires:       libvulkan1
%else
Requires:       vulkan-loader
%endif

%description -n libglint
Shared GPU UI library, bundled fonts, header, and pkg-config metadata for Bwliss and KitWM.

%package -n kitwm
Summary:        KitWM Smithay Vulkan Wayland compositor and helpers
License:        GPL-3.0-or-later AND MIT
Requires:       bwliss-shell = %{version}-%{release}
Requires:       libatomical = %{version}-%{release}
Requires:       libglint = %{version}-%{release}
Recommends:     seatd

%description -n kitwm
Vulkan Wayland compositor with kit-picker, talkit, GTK preload shim, and aosp-cursors.

%package -n bwliss-shell
Summary:        Bwliss native Wayland shell, session, wallpapers, and portal metadata
License:        MPL-2.0 AND GPL-3.0-or-later
Requires:       libatomical = %{version}-%{release}
Requires:       libglint = %{version}-%{release}
Requires:       libsystematics = %{version}-%{release}
Requires:       bwliss-wallpaper = %{version}-%{release}
%if 0%{?suse_version}
Requires:       dbus-1
%else
Requires:       dbus
%endif
Recommends:     xdg-desktop-portal

%description -n bwliss-shell
Bwliss shell binary, embedded libbwliss_shell.so, bwlissctl, session launcher,
wallpapers, icon theme, and portal configuration.

%package -n bwliss-files
Summary:        Bwliss file manager and XDG FileChooser portal backend
License:        MPL-2.0
Requires:       libglint = %{version}-%{release}
Requires:       libsystematics = %{version}-%{release}
Recommends:     xdg-desktop-portal

%description -n bwliss-files
Native Material 3 Expressive file manager and XDG FileChooser portal backend.

%package -n bwliss-screenshot
Summary:        Bwliss Wayland screenshot utility
License:        MPL-2.0
Requires:       libglint = %{version}-%{release}
Requires:       libsystematics = %{version}-%{release}

%description -n bwliss-screenshot
Native Wayland screenshot capture utility for Bwliss.

%package -n configure-system
Summary:        Bwliss system settings application and default configuration
License:        MPL-2.0
Requires:       libglint = %{version}-%{release}
Requires:       libsystematics = %{version}-%{release}
Requires:       bwliss-wallpaper = %{version}-%{release}
Requires:       python3

%description -n configure-system
Settings application and default configuration files for Bwliss and KitWM.

%package -n bwliss-wallpaper
Summary:        Native Wayland wallpaper daemon with GPU transitions for Bwliss and KitWM
License:        MIT
Requires:       libglint = %{version}-%{release}
Recommends:     ffmpeg

%description -n bwliss-wallpaper
Wayland layer-shell wallpaper daemon rendering GPU transitions in WGSL.

%package -n bwliss-greeter
Summary:        Animated greetd login screen for Bwliss and KitWM
License:        MPL-2.0
Requires:       kitwm = %{version}-%{release}
Requires:       libatomical = %{version}-%{release}
Requires:       libglint = %{version}-%{release}
Requires:       libsystematics = %{version}-%{release}
Recommends:     greetd

%description -n bwliss-greeter
Animated greetd login screen built with libglint and launched via KitWM.

%prep
%autosetup -n %{name}-%{version}

%build
RUSTFLAGS="-Copt-level=3 -Cdebuginfo=0 -Ccodegen-units=16 --cap-lints=warn" \
make \
    CARGO_OFFLINE=1 \
    PROFILE=release \
    PREFIX=%{_prefix} \
    BINDIR=%{_bindir} \
    LIBDIR=%{_libdir}/bwliss \
    INCLUDEDIR=%{_includedir}/bwliss \
    PKGCONFIGDIR=%{_libdir}/pkgconfig \
    DATADIR=%{_datadir} \
    build

%install
for target in install-libsystematics install-libatomical install-libglint install-kitwm \
              install-bwliss-shell install-bwliss-files install-bwliss-screenshot install-bwliss-wallpaper install-bwliss-greeter install-configure-system; do
    make \
        CARGO_OFFLINE=1 \
        SKIP_BUILD=1 \
        PROFILE=release \
        DESTDIR=%{buildroot} \
        PREFIX=%{_prefix} \
        BINDIR=%{_bindir} \
        LIBDIR=%{_libdir}/bwliss \
        INCLUDEDIR=%{_includedir}/bwliss \
        PKGCONFIGDIR=%{_libdir}/pkgconfig \
        DATADIR=%{_datadir} \
        "$target"
done
# Regenerate all three .pc files after per-package targets prune siblings.
bash scripts/gen-pkgconfig.sh \
    --prefix %{_prefix} \
    --libdir %{_libdir}/bwliss \
    --includedir %{_includedir}/bwliss \
    --out %{buildroot}%{_libdir}/pkgconfig

%files -n libsystematics
%dir %{_libdir}/bwliss
%{_libdir}/bwliss/libsystematics.so
%dir %{_includedir}/bwliss
%{_includedir}/bwliss/systematics.h
%{_libdir}/pkgconfig/libsystematics.pc
%license %{_datadir}/licenses/libsystematics/*

%files -n libatomical
%dir %{_libdir}/bwliss
%{_libdir}/bwliss/libatomical.so
%dir %{_includedir}/bwliss
%{_includedir}/bwliss/atomical.h
%{_libdir}/pkgconfig/libatomical.pc
%license %{_datadir}/licenses/libatomical/*

%files -n libglint
%dir %{_libdir}/bwliss
%{_libdir}/bwliss/libglint.so
%dir %{_includedir}/bwliss
%{_includedir}/bwliss/glint.h
%{_libdir}/pkgconfig/libglint.pc
%dir %{_datadir}/fonts/bwliss
%{_datadir}/fonts/bwliss/*
%license %{_datadir}/licenses/libglint/*

%files -n kitwm
%{_bindir}/kitwm
%{_bindir}/kit-picker
%{_bindir}/talkit
%dir %{_libdir}/bwliss
%{_libdir}/bwliss/kit-gtk-nocsd.so
%{_datadir}/icons/aosp-cursors
%license %{_datadir}/licenses/kitwm/*

%files -n bwliss-shell
%{_bindir}/bwliss-session
%{_bindir}/bwliss-shell
%{_bindir}/bwlissctl
%dir %{_libdir}/bwliss
%{_libdir}/bwliss/libbwliss_shell.so
%{_datadir}/wayland-sessions/bwliss.desktop
%{_datadir}/xdg-desktop-portal/portals/bwliss.portal
%{_datadir}/xdg-desktop-portal/kit-portals.conf
%{_datadir}/icons/Bwliss-MacTahoe
%{_datadir}/icons/Bwliss-MacTahoe-dark
%dir %{_datadir}/wallpapers/bwliss
%{_datadir}/wallpapers/bwliss/*
%license %{_datadir}/licenses/bwliss-shell/*

%files -n bwliss-files
%{_bindir}/bwliss-files
%{_datadir}/dbus-1/services/org.freedesktop.impl.portal.desktop.bwliss.service
%{_datadir}/applications/bwliss-files.desktop
%{_datadir}/icons/hicolor/scalable/apps/net.buwryy.BwlissFiles.svg
%license %{_datadir}/licenses/bwliss-files/*

%files -n bwliss-screenshot
%{_bindir}/bwliss-screenshot
%{_datadir}/applications/bwliss-screenshot.desktop
%license %{_datadir}/licenses/bwliss-screenshot/*

%files -n configure-system
%{_bindir}/configure-system
%{_datadir}/applications/bwliss-settings.desktop
%{_datadir}/icons/hicolor/scalable/apps/net.buwryy.BwlissConfigureSystem.svg
%dir %{_datadir}/bwliss/defaults
%{_datadir}/bwliss/defaults/*
%license %{_datadir}/licenses/configure-system/*

%files -n bwliss-wallpaper
%{_bindir}/bwliss-wallpaper
%license %{_datadir}/licenses/bwliss-wallpaper/*

%files -n bwliss-greeter
%{_bindir}/bwliss-greeter
%{_bindir}/bwliss-greeter-session
%dir %{_datadir}/bwliss/greetd
%{_datadir}/bwliss/greetd/config.toml
%{_datadir}/bwliss/greetd/kit-config.py
%license %{_datadir}/licenses/bwliss-greeter/*

%changelog
* Tue Dec 29 2026 buwryy <hello@buwryy.net> - 0.1.0-1
- Split into individual component packages without a bwliss meta-package
