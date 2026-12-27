Name:           bwliss
Version:        0.1.0
Release:        1%{?dist}
Summary:        Bwliss desktop suite and KitWM Vulkan Wayland compositor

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
Requires:       dbus-1
Requires:       fontconfig
Requires:       libvulkan1
Requires:       python3
%else
BuildRequires:  ninja-build
BuildRequires:  cargo
BuildRequires:  pkgconf-pkg-config
BuildRequires:  rust
BuildRequires:  vulkan-headers
Requires:       dbus
Requires:       fontconfig
Requires:       python3
Requires:       vulkan-loader
%endif

Recommends:     seatd
Recommends:     xdg-desktop-portal

Provides:       bwliss-shell = %{version}-%{release}
Provides:       bwliss-files = %{version}-%{release}
Provides:       bwliss-screenshot = %{version}-%{release}
Provides:       configure-system = %{version}-%{release}
Provides:       kitwm = %{version}-%{release}
Provides:       libatomical = %{version}-%{release}
Provides:       libglint = %{version}-%{release}
Provides:       libsystematics = %{version}-%{release}

%global debug_package %{nil}

%description
Bwliss is a native Rust/Vulkan Wayland desktop environment paired with the
KitWM Smithay compositor, Bwliss Shell, Bwliss Files (including an XDG
FileChooser portal backend), Bwliss Screenshot, Configure System, and the
libatomical, libglint, and libsystematics shared libraries.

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
    install

%files
%{_bindir}/bwliss-session
%{_bindir}/bwliss-shell
%{_bindir}/bwlissctl
%{_bindir}/bwliss-files
%{_bindir}/bwliss-screenshot
%{_bindir}/configure-system
%{_bindir}/kitwm
%{_bindir}/kit-picker
%{_bindir}/talkit
%dir %{_libdir}/bwliss
%{_libdir}/bwliss/libatomical.so
%{_libdir}/bwliss/libglint.so
%{_libdir}/bwliss/libsystematics.so
%{_libdir}/bwliss/kit-gtk-nocsd.so
%dir %{_includedir}/bwliss
%{_includedir}/bwliss/atomical.h
%{_includedir}/bwliss/glint.h
%{_includedir}/bwliss/systematics.h
%{_libdir}/pkgconfig/libatomical.pc
%{_libdir}/pkgconfig/libglint.pc
%{_libdir}/pkgconfig/libsystematics.pc
%{_datadir}/wayland-sessions/bwliss.desktop
%{_datadir}/xdg-desktop-portal/portals/bwliss.portal
%{_datadir}/xdg-desktop-portal/kit-portals.conf
%{_datadir}/dbus-1/services/org.freedesktop.impl.portal.desktop.bwliss.service
%{_datadir}/applications/bwliss-files.desktop
%{_datadir}/applications/bwliss-settings.desktop
%{_datadir}/applications/bwliss-screenshot.desktop
%{_datadir}/icons/hicolor/scalable/apps/net.buwryy.BwlissFiles.svg
%{_datadir}/icons/hicolor/scalable/apps/net.buwryy.BwlissConfigureSystem.svg
%{_datadir}/icons/aosp-cursors
%{_datadir}/icons/Bwliss-MacTahoe
%{_datadir}/icons/Bwliss-MacTahoe-dark
%dir %{_datadir}/fonts/bwliss
%{_datadir}/fonts/bwliss/*
%dir %{_datadir}/bwliss/defaults
%{_datadir}/bwliss/defaults/*
%dir %{_datadir}/wallpapers/bwliss
%{_datadir}/wallpapers/bwliss/*
%license %{_datadir}/licenses/bwliss/*

%changelog
* Sat Dec 26 2026 buwryy <hello@buwryy.net> - 0.1.0-1
- Initial Bwliss + KitWM RPM package for Fedora and openSUSE
