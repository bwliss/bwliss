# Unified build system for Bwliss + KitWM + shared libraries + GTK preload shim.

SHELL := bash
.SHELLFLAGS := -euo pipefail -c

ROOT_DIR      := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
CARGO         ?= cargo
PROFILE       ?= release
CARGO_OFFLINE ?= 0
SKIP_BUILD    ?= 0

ifeq ($(SKIP_BUILD),1)
INSTALL_LIBS_DEPS  :=
INSTALL_SHELL_DEPS := install-libs
INSTALL_KIT_DEPS   := install-cursors
else
INSTALL_LIBS_DEPS  := build-libs
INSTALL_SHELL_DEPS := install-libs build-shell
INSTALL_KIT_DEPS   := build-kit build-preload install-cursors
endif

DESTDIR       ?=
PREFIX        ?= $(HOME)/.local
BINDIR        ?= $(PREFIX)/bin
LIBDIR        ?= $(PREFIX)/lib/bwliss
INCLUDEDIR    ?= $(PREFIX)/include/bwliss
PKGCONFIGDIR  ?= $(PREFIX)/lib/pkgconfig
DATADIR       ?= $(PREFIX)/share

ROOT_MANIFEST    := $(ROOT_DIR)/Cargo.toml
KIT_MANIFEST     := $(ROOT_DIR)/kit/Cargo.toml
PRELOAD_MANIFEST := $(ROOT_DIR)/kit/preload/kit-gtk-nocsd/Cargo.toml

ROOT_TARGET    := $(abspath $(or $(CARGO_TARGET_DIR),$(ROOT_DIR)/target))
KIT_TARGET     := $(abspath $(or $(CARGO_TARGET_DIR),$(ROOT_DIR)/kit/target))
PRELOAD_TARGET := $(abspath $(or $(CARGO_TARGET_DIR),$(ROOT_DIR)/kit/preload/kit-gtk-nocsd/target))

ifeq ($(PROFILE),release)
CARGO_PROFILE_FLAG := --release
PROFILE_DIR        := release
else ifeq ($(PROFILE),debug)
CARGO_PROFILE_FLAG :=
PROFILE_DIR        := debug
else
$(error unsupported PROFILE '$(PROFILE)' (expected release or debug))
endif

ifeq ($(CARGO_OFFLINE),1)
CARGO_EXTRA_FLAGS := --offline --frozen
else
CARGO_EXTRA_FLAGS := --locked
endif

ROOT_OUT    := $(ROOT_TARGET)/$(PROFILE_DIR)
KIT_OUT     := $(KIT_TARGET)/$(PROFILE_DIR)
PRELOAD_OUT := $(PRELOAD_TARGET)/$(PROFILE_DIR)

ROOT_CARGO    = cd "$(ROOT_DIR)" && CARGO_TARGET_DIR="$(ROOT_TARGET)" $(CARGO)
KIT_CARGO     = cd "$(dir $(KIT_MANIFEST))" && CARGO_TARGET_DIR="$(KIT_TARGET)" $(CARGO)
PRELOAD_CARGO = cd "$(dir $(PRELOAD_MANIFEST))" && CARGO_TARGET_DIR="$(PRELOAD_TARGET)" $(CARGO)

SHARED_LIBS := atomical glint systematics
SHELL_PKGS  := glint configure-system bwliss-screenshot bwliss-files bwliss-wallpaper bwliss-shell

SUBREPOS := . libatomical libglint bwliss-core libsystematics configure-system bwliss-screenshot bwliss-files bwliss-wallpaper Bwliss-Shell kit

define install_atomic
	@if [[ ! -f "$(2)" ]] || ! cmp -s "$(1)" "$(2)"; then \
		install -d "$(dir $(2))"; \
		tmp="$$(mktemp "$(2).XXXXXX")"; \
		trap 'rm -f "$$tmp"' EXIT; \
		install -m $(3) "$(1)" "$$tmp"; \
		if [[ "$(PROFILE)" == release && "$(3)" == 0755 ]] && command -v strip >/dev/null 2>&1; then \
			strip --strip-unneeded "$$tmp" >/dev/null 2>&1 || true; \
		fi; \
		mv -fT "$$tmp" "$(2)"; \
		echo "installed $(2)"; \
	fi
endef

.PHONY: all build build-debug build-libs build-shell build-workspace build-kit build-preload \
        check test test-workspace test-kit test-preload clippy pkgconfig dist \
        install install-libs install-shell install-kit install-cursors install-icon-theme install-desktop install-fonts \
        install-defaults install-wallpapers install-licenses \
        install-libsystematics install-libatomical install-libglint install-kitwm \
        install-bwliss-shell install-bwliss-wallpaper install-bwliss-greeter install-bwliss-files install-bwliss-screenshot install-configure-system \
        install-portal uninstall-portal restart status clean help

all: build

help:
	@printf "Bwliss + KitWM unified build targets (PROFILE=%s PREFIX=%s)\n\n" "$(PROFILE)" "$(PREFIX)"
	@printf "  build             Build root workspace, kit workspace, GTK preload shim, and .pc files\n"
	@printf "  build-debug       Build everything with PROFILE=debug\n"
	@printf "  build-libs        Build shared libraries (atomical, glint, systematics)\n"
	@printf "  build-shell       Build shell stack (glint, configure-system, screenshot, files, shell)\n"
	@printf "  build-kit         Build kit workspace (kitwm, kit-picker, talkit)\n"
	@printf "  build-preload     Build kit-gtk-nocsd LD_PRELOAD shim\n"
	@printf "  check             Cargo check across all three trees\n"
	@printf "  test              Run tests across root workspace, kit workspace, and preload\n"
	@printf "  clippy            Run clippy across all three trees\n"
	@printf "  pkgconfig         Generate libatomical.pc, libglint.pc, libsystematics.pc\n"
	@printf "  dist              Build vendored source tarball via packaging/scripts/make-source-tarball.sh\n"
	@printf "  install           Build and install binaries, .so libs, headers, .pc, and desktop/portal files\n"
	@printf "  install-libs      Install .so libraries, headers, and pkg-config files\n"
	@printf "  install-shell     Install shell apps and shared libraries\n"
	@printf "  install-kit       Install kitwm, kit-picker, talkit, and kit-gtk-nocsd.so\n"
	@printf "  install-desktop   Install Wayland session, portal, D-Bus service, and .desktop entries\n"
	@printf "  install-fonts     Install bundled fonts and Material Symbols to DATADIR/fonts/bwliss\n"
	@printf "  install-portal    Register bwliss-files as the user XDG FileChooser portal backend\n"
	@printf "  uninstall-portal  Remove the user bwliss-files XDG FileChooser portal registration\n"
	@printf "  restart           Rebuild shell stack and restart bwliss-shell\n"
	@printf "  status            Show short git status across root and every nested repo\n"
	@printf "  clean             Clean target directories across all three Cargo trees\n"

build: build-workspace build-kit build-preload pkgconfig

build-debug:
	@$(MAKE) PROFILE=debug build

build-libs:
	$(ROOT_CARGO) build $(CARGO_PROFILE_FLAG) $(CARGO_EXTRA_FLAGS) \
		$(addprefix -p ,$(SHARED_LIBS))

build-shell:
	$(ROOT_CARGO) build $(CARGO_PROFILE_FLAG) $(CARGO_EXTRA_FLAGS) \
		$(addprefix -p ,$(SHELL_PKGS))

build-workspace:
	$(ROOT_CARGO) build --workspace --exclude bwliss-setup $(CARGO_PROFILE_FLAG) $(CARGO_EXTRA_FLAGS)

build-kit:
	$(KIT_CARGO) build --workspace $(CARGO_PROFILE_FLAG) $(CARGO_EXTRA_FLAGS)

build-preload:
	$(PRELOAD_CARGO) build $(CARGO_PROFILE_FLAG) $(CARGO_EXTRA_FLAGS)
	install -m 0755 "$(PRELOAD_OUT)/libkit_gtk_nocsd.so" "$(ROOT_DIR)/kit/preload/kit-gtk-nocsd.so"

check:
	$(ROOT_CARGO) check --workspace --all-targets $(CARGO_EXTRA_FLAGS)
	$(KIT_CARGO) check --workspace --all-targets $(CARGO_EXTRA_FLAGS)
	$(PRELOAD_CARGO) check --all-targets $(CARGO_EXTRA_FLAGS)

test: test-workspace test-kit test-preload

test-workspace:
	$(ROOT_CARGO) test --workspace $(CARGO_EXTRA_FLAGS)

test-kit:
	$(KIT_CARGO) test --workspace $(CARGO_EXTRA_FLAGS)

test-preload:
	$(PRELOAD_CARGO) test $(CARGO_EXTRA_FLAGS)

clippy:
	$(ROOT_CARGO) clippy --workspace --all-targets $(CARGO_EXTRA_FLAGS)
	$(KIT_CARGO) clippy --workspace --all-targets $(CARGO_EXTRA_FLAGS)
	$(PRELOAD_CARGO) clippy --all-targets $(CARGO_EXTRA_FLAGS)

pkgconfig:
	bash "$(ROOT_DIR)/scripts/gen-pkgconfig.sh" \
		--prefix "$(PREFIX)" \
		--libdir "$(LIBDIR)" \
		--includedir "$(INCLUDEDIR)" \
		--out "$(ROOT_TARGET)/pkgconfig"

dist:
	bash "$(ROOT_DIR)/packaging/scripts/make-source-tarball.sh" "$$(tr -d '\r\n' < "$(ROOT_DIR)/VERSION")" "$(ROOT_DIR)/dist"

install-libs: $(INSTALL_LIBS_DEPS)
	$(call install_atomic,$(ROOT_OUT)/libatomical.so,$(DESTDIR)$(LIBDIR)/libatomical.so,0755)
	$(call install_atomic,$(ROOT_OUT)/libglint.so,$(DESTDIR)$(LIBDIR)/libglint.so,0755)
	$(call install_atomic,$(ROOT_OUT)/libsystematics.so,$(DESTDIR)$(LIBDIR)/libsystematics.so,0755)
	$(call install_atomic,$(ROOT_DIR)/libatomical/include/atomical.h,$(DESTDIR)$(INCLUDEDIR)/atomical.h,0644)
	$(call install_atomic,$(ROOT_DIR)/libglint/include/glint.h,$(DESTDIR)$(INCLUDEDIR)/glint.h,0644)
	$(call install_atomic,$(ROOT_DIR)/libsystematics/include/systematics.h,$(DESTDIR)$(INCLUDEDIR)/systematics.h,0644)
	bash "$(ROOT_DIR)/scripts/gen-pkgconfig.sh" \
		--prefix "$(PREFIX)" \
		--libdir "$(LIBDIR)" \
		--includedir "$(INCLUDEDIR)" \
		--out "$(DESTDIR)$(PKGCONFIGDIR)"

install-shell: $(INSTALL_SHELL_DEPS)
	$(call install_atomic,$(ROOT_OUT)/configure-system,$(DESTDIR)$(BINDIR)/configure-system,0755)
	$(call install_atomic,$(ROOT_OUT)/bwliss-screenshot,$(DESTDIR)$(BINDIR)/bwliss-screenshot,0755)
	$(call install_atomic,$(ROOT_OUT)/bwliss-files,$(DESTDIR)$(BINDIR)/bwliss-files,0755)
	$(call install_atomic,$(ROOT_OUT)/bwliss-shell,$(DESTDIR)$(BINDIR)/bwliss-shell,0755)
	$(call install_atomic,$(ROOT_OUT)/bwlissctl,$(DESTDIR)$(BINDIR)/bwlissctl,0755)
	$(call install_atomic,$(ROOT_OUT)/libbwliss_shell.so,$(DESTDIR)$(LIBDIR)/libbwliss_shell.so,0755)

install-libsystematics:
	$(call install_atomic,$(ROOT_OUT)/libsystematics.so,$(DESTDIR)$(LIBDIR)/libsystematics.so,0755)
	$(call install_atomic,$(ROOT_DIR)/libsystematics/include/systematics.h,$(DESTDIR)$(INCLUDEDIR)/systematics.h,0644)
	bash "$(ROOT_DIR)/scripts/gen-pkgconfig.sh" \
		--prefix "$(PREFIX)" \
		--libdir "$(LIBDIR)" \
		--includedir "$(INCLUDEDIR)" \
		--out "$(DESTDIR)$(PKGCONFIGDIR)"
	rm -f "$(DESTDIR)$(PKGCONFIGDIR)/libatomical.pc" "$(DESTDIR)$(PKGCONFIGDIR)/libglint.pc"
	install -d "$(DESTDIR)$(DATADIR)/licenses/libsystematics"
	install -m 0644 "$(ROOT_DIR)/libsystematics/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/libsystematics/LICENSE"

install-libatomical:
	$(call install_atomic,$(ROOT_OUT)/libatomical.so,$(DESTDIR)$(LIBDIR)/libatomical.so,0755)
	$(call install_atomic,$(ROOT_DIR)/libatomical/include/atomical.h,$(DESTDIR)$(INCLUDEDIR)/atomical.h,0644)
	bash "$(ROOT_DIR)/scripts/gen-pkgconfig.sh" \
		--prefix "$(PREFIX)" \
		--libdir "$(LIBDIR)" \
		--includedir "$(INCLUDEDIR)" \
		--out "$(DESTDIR)$(PKGCONFIGDIR)"
	rm -f "$(DESTDIR)$(PKGCONFIGDIR)/libglint.pc" "$(DESTDIR)$(PKGCONFIGDIR)/libsystematics.pc"
	install -d "$(DESTDIR)$(DATADIR)/licenses/libatomical"
	install -m 0644 "$(ROOT_DIR)/libatomical/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/libatomical/LICENSE"

install-libglint:
	$(call install_atomic,$(ROOT_OUT)/libglint.so,$(DESTDIR)$(LIBDIR)/libglint.so,0755)
	$(call install_atomic,$(ROOT_DIR)/libglint/include/glint.h,$(DESTDIR)$(INCLUDEDIR)/glint.h,0644)
	bash "$(ROOT_DIR)/scripts/gen-pkgconfig.sh" \
		--prefix "$(PREFIX)" \
		--libdir "$(LIBDIR)" \
		--includedir "$(INCLUDEDIR)" \
		--out "$(DESTDIR)$(PKGCONFIGDIR)"
	rm -f "$(DESTDIR)$(PKGCONFIGDIR)/libatomical.pc" "$(DESTDIR)$(PKGCONFIGDIR)/libsystematics.pc"
	install -d "$(DESTDIR)$(DATADIR)/fonts/bwliss" "$(DESTDIR)$(DATADIR)/licenses/libglint"
	cd "$(ROOT_DIR)/libglint/assets/fonts" && \
		install -m 0644 $(FONT_FILES) "$(DESTDIR)$(DATADIR)/fonts/bwliss/" && \
		install -m 0644 $(FONT_NOTICES) "$(DESTDIR)$(DATADIR)/licenses/libglint/"
	install -m 0644 "$(ROOT_DIR)/libglint/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/libglint/LICENSE"
	@if [[ -f "$(ROOT_DIR)/libglint/NOTICE" ]]; then \
		install -m 0644 "$(ROOT_DIR)/libglint/NOTICE" "$(DESTDIR)$(DATADIR)/licenses/libglint/NOTICE"; \
	fi

install-kitwm: install-cursors
	$(call install_atomic,$(KIT_OUT)/kitwm,$(DESTDIR)$(BINDIR)/kitwm,0755)
	$(call install_atomic,$(KIT_OUT)/kit-picker,$(DESTDIR)$(BINDIR)/kit-picker,0755)
	$(call install_atomic,$(KIT_OUT)/talkit,$(DESTDIR)$(BINDIR)/talkit,0755)
	$(call install_atomic,$(PRELOAD_OUT)/libkit_gtk_nocsd.so,$(DESTDIR)$(LIBDIR)/kit-gtk-nocsd.so,0755)
	install -d "$(DESTDIR)$(DATADIR)/licenses/kitwm"
	@if [[ -f "$(ROOT_DIR)/kit/LICENSE" ]]; then \
		install -m 0644 "$(ROOT_DIR)/kit/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/kitwm/LICENSE"; \
	fi
	@if [[ -f "$(ROOT_DIR)/kit/assets/cursors/aosp-cursors/NOTICE" ]]; then \
		install -m 0644 "$(ROOT_DIR)/kit/assets/cursors/aosp-cursors/NOTICE" "$(DESTDIR)$(DATADIR)/licenses/kitwm/NOTICE-aosp-cursors"; \
	fi

install-bwliss-shell: install-wallpapers
	$(call install_atomic,$(ROOT_OUT)/bwliss-shell,$(DESTDIR)$(BINDIR)/bwliss-shell,0755)
	$(call install_atomic,$(ROOT_OUT)/bwlissctl,$(DESTDIR)$(BINDIR)/bwlissctl,0755)
	$(call install_atomic,$(ROOT_OUT)/libbwliss_shell.so,$(DESTDIR)$(LIBDIR)/libbwliss_shell.so,0755)
	$(call install_atomic,$(ROOT_DIR)/packaging/share/bwliss-session,$(DESTDIR)$(BINDIR)/bwliss-session,0755)
	install -d "$(DESTDIR)$(DATADIR)/wayland-sessions"
	sed 's|@BINDIR@|$(BINDIR)|g' "$(ROOT_DIR)/packaging/share/bwliss.desktop" \
		> "$(DESTDIR)$(DATADIR)/wayland-sessions/bwliss.desktop"
	chmod 0644 "$(DESTDIR)$(DATADIR)/wayland-sessions/bwliss.desktop"
	$(call install_atomic,$(ROOT_DIR)/packaging/share/bwliss.portal,$(DESTDIR)$(DATADIR)/xdg-desktop-portal/portals/bwliss.portal,0644)
	$(call install_atomic,$(ROOT_DIR)/packaging/share/kit-portals.conf,$(DESTDIR)$(DATADIR)/xdg-desktop-portal/kit-portals.conf,0644)
	@for theme in Bwliss-MacTahoe Bwliss-MacTahoe-dark; do \
		if [[ -d "$(ROOT_DIR)/packaging/share/icons/$$theme" ]]; then \
			install -d "$(DESTDIR)$(DATADIR)/icons"; \
			rm -rf "$(DESTDIR)$(DATADIR)/icons/$$theme"; \
			cp -a "$(ROOT_DIR)/packaging/share/icons/$$theme" "$(DESTDIR)$(DATADIR)/icons/$$theme"; \
		fi; \
	done
	install -d "$(DESTDIR)$(DATADIR)/licenses/bwliss-shell"
	install -m 0644 "$(ROOT_DIR)/Bwliss-Shell/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/bwliss-shell/LICENSE"
	install -m 0644 "$(ROOT_DIR)/bwliss-core/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/bwliss-shell/LICENSE-bwliss-core"
	@if [[ -f "$(ROOT_DIR)/packaging/share/icons/Bwliss-MacTahoe-dark/COPYING" ]]; then \
		install -m 0644 "$(ROOT_DIR)/packaging/share/icons/Bwliss-MacTahoe-dark/COPYING" "$(DESTDIR)$(DATADIR)/licenses/bwliss-shell/LICENSE-MacTahoe-icon-theme"; \
	fi
	@if [[ -f "$(ROOT_DIR)/packaging/share/icons/Bwliss-MacTahoe-dark/AUTHORS" ]]; then \
		install -m 0644 "$(ROOT_DIR)/packaging/share/icons/Bwliss-MacTahoe-dark/AUTHORS" "$(DESTDIR)$(DATADIR)/licenses/bwliss-shell/AUTHORS-MacTahoe-icon-theme"; \
	fi

install-bwliss-wallpaper:
	$(call install_atomic,$(ROOT_OUT)/bwliss-wallpaper,$(DESTDIR)$(BINDIR)/bwliss-wallpaper,0755)
	install -d "$(DESTDIR)$(DATADIR)/licenses/bwliss-wallpaper"
	install -m 0644 "$(ROOT_DIR)/bwliss-wallpaper/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/bwliss-wallpaper/LICENSE"

install-bwliss-greeter:
	$(call install_atomic,$(ROOT_OUT)/bwliss-greeter,$(DESTDIR)$(BINDIR)/bwliss-greeter,0755)
	$(call install_atomic,$(ROOT_DIR)/bwliss-greeter/config/bwliss-greeter-session,$(DESTDIR)$(BINDIR)/bwliss-greeter-session,0755)
	$(call install_atomic,$(ROOT_DIR)/bwliss-greeter/config/greetd.toml,$(DESTDIR)$(DATADIR)/bwliss/greetd/config.toml,0644)
	$(call install_atomic,$(ROOT_DIR)/bwliss-greeter/config/kit-config.py,$(DESTDIR)$(DATADIR)/bwliss/greetd/kit-config.py,0644)
	install -d "$(DESTDIR)$(DATADIR)/licenses/bwliss-greeter"
	install -m 0644 "$(ROOT_DIR)/bwliss-greeter/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/bwliss-greeter/LICENSE"

install-bwliss-files:
	$(call install_atomic,$(ROOT_OUT)/bwliss-files,$(DESTDIR)$(BINDIR)/bwliss-files,0755)
	install -d "$(DESTDIR)$(DATADIR)/dbus-1/services"
	sed "s|@BINDIR@|$(BINDIR)|g" \
		"$(ROOT_DIR)/packaging/share/org.freedesktop.impl.portal.desktop.bwliss.service.in" \
		> "$(DESTDIR)$(DATADIR)/dbus-1/services/org.freedesktop.impl.portal.desktop.bwliss.service"
	chmod 0644 "$(DESTDIR)$(DATADIR)/dbus-1/services/org.freedesktop.impl.portal.desktop.bwliss.service"
	$(call install_atomic,$(ROOT_DIR)/packaging/share/bwliss-files.desktop,$(DESTDIR)$(DATADIR)/applications/bwliss-files.desktop,0644)
	$(call install_atomic,$(ROOT_DIR)/packaging/share/icons/hicolor/scalable/apps/net.buwryy.BwlissFiles.svg,$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/net.buwryy.BwlissFiles.svg,0644)
	install -d "$(DESTDIR)$(DATADIR)/licenses/bwliss-files"
	install -m 0644 "$(ROOT_DIR)/bwliss-files/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/bwliss-files/LICENSE"

install-bwliss-screenshot:
	$(call install_atomic,$(ROOT_OUT)/bwliss-screenshot,$(DESTDIR)$(BINDIR)/bwliss-screenshot,0755)
	$(call install_atomic,$(ROOT_DIR)/packaging/share/bwliss-screenshot.desktop,$(DESTDIR)$(DATADIR)/applications/bwliss-screenshot.desktop,0644)
	install -d "$(DESTDIR)$(DATADIR)/licenses/bwliss-screenshot"
	install -m 0644 "$(ROOT_DIR)/bwliss-screenshot/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/bwliss-screenshot/LICENSE"

install-configure-system:
	$(call install_atomic,$(ROOT_OUT)/configure-system,$(DESTDIR)$(BINDIR)/configure-system,0755)
	$(call install_atomic,$(ROOT_DIR)/packaging/share/bwliss-settings.desktop,$(DESTDIR)$(DATADIR)/applications/bwliss-settings.desktop,0644)
	$(call install_atomic,$(ROOT_DIR)/packaging/share/icons/hicolor/scalable/apps/net.buwryy.BwlissConfigureSystem.svg,$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/net.buwryy.BwlissConfigureSystem.svg,0644)
	install -d "$(DESTDIR)$(DATADIR)/bwliss/defaults"
	$(call install_atomic,$(ROOT_DIR)/configure-system/assets/defaults/preferences.json,$(DESTDIR)$(DATADIR)/bwliss/defaults/preferences.json,0644)
	$(call install_atomic,$(ROOT_DIR)/configure-system/assets/defaults/kit-config.py,$(DESTDIR)$(DATADIR)/bwliss/defaults/kit-config.py,0644)
	install -d "$(DESTDIR)$(DATADIR)/licenses/configure-system"
	install -m 0644 "$(ROOT_DIR)/configure-system/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/configure-system/LICENSE"

install-cursors:
	@if [[ -d "$(ROOT_DIR)/kit/assets/cursors/aosp-cursors" ]]; then \
		install -d "$(DESTDIR)$(DATADIR)/icons"; \
		rm -rf "$(DESTDIR)$(DATADIR)/icons/aosp-cursors"; \
		cp -a "$(ROOT_DIR)/kit/assets/cursors/aosp-cursors" "$(DESTDIR)$(DATADIR)/icons/aosp-cursors"; \
		echo "installed $(DESTDIR)$(DATADIR)/icons/aosp-cursors"; \
	fi

install-icon-theme:
	@for theme in Bwliss-MacTahoe Bwliss-MacTahoe-dark; do \
		if [[ -d "$(ROOT_DIR)/packaging/share/icons/$$theme" ]]; then \
			install -d "$(DESTDIR)$(DATADIR)/icons"; \
			rm -rf "$(DESTDIR)$(DATADIR)/icons/$$theme"; \
			cp -a "$(ROOT_DIR)/packaging/share/icons/$$theme" "$(DESTDIR)$(DATADIR)/icons/$$theme"; \
			if [[ -z "$(DESTDIR)" && "$(PREFIX)" != /nix/* ]] && command -v gtk-update-icon-cache >/dev/null 2>&1; then \
				gtk-update-icon-cache -f -t "$(DATADIR)/icons/$$theme" >/dev/null 2>&1 || true; \
			fi; \
			echo "installed $(DESTDIR)$(DATADIR)/icons/$$theme"; \
		fi; \
	done
	@if [[ -f "$(ROOT_DIR)/packaging/share/icons/Bwliss-MacTahoe-dark/COPYING" ]]; then \
		install -d "$(DESTDIR)$(DATADIR)/licenses/bwliss"; \
		install -m 0644 "$(ROOT_DIR)/packaging/share/icons/Bwliss-MacTahoe-dark/COPYING" "$(DESTDIR)$(DATADIR)/licenses/bwliss/LICENSE-MacTahoe-icon-theme"; \
	fi
	@if [[ -f "$(ROOT_DIR)/packaging/share/icons/Bwliss-MacTahoe-dark/AUTHORS" ]]; then \
		install -d "$(DESTDIR)$(DATADIR)/licenses/bwliss"; \
		install -m 0644 "$(ROOT_DIR)/packaging/share/icons/Bwliss-MacTahoe-dark/AUTHORS" "$(DESTDIR)$(DATADIR)/licenses/bwliss/AUTHORS-MacTahoe-icon-theme"; \
	fi

install-kit: $(INSTALL_KIT_DEPS)
	$(call install_atomic,$(KIT_OUT)/kitwm,$(DESTDIR)$(BINDIR)/kitwm,0755)
	$(call install_atomic,$(KIT_OUT)/kit-picker,$(DESTDIR)$(BINDIR)/kit-picker,0755)
	$(call install_atomic,$(KIT_OUT)/talkit,$(DESTDIR)$(BINDIR)/talkit,0755)
	$(call install_atomic,$(PRELOAD_OUT)/libkit_gtk_nocsd.so,$(DESTDIR)$(LIBDIR)/kit-gtk-nocsd.so,0755)

install-desktop:
	$(call install_atomic,$(ROOT_DIR)/packaging/share/bwliss-session,$(DESTDIR)$(BINDIR)/bwliss-session,0755)
	install -d "$(DESTDIR)$(DATADIR)/wayland-sessions"
	sed 's|@BINDIR@|$(BINDIR)|g' "$(ROOT_DIR)/packaging/share/bwliss.desktop" \
		> "$(DESTDIR)$(DATADIR)/wayland-sessions/bwliss.desktop"
	chmod 0644 "$(DESTDIR)$(DATADIR)/wayland-sessions/bwliss.desktop"
	$(call install_atomic,$(ROOT_DIR)/packaging/share/bwliss.portal,$(DESTDIR)$(DATADIR)/xdg-desktop-portal/portals/bwliss.portal,0644)
	$(call install_atomic,$(ROOT_DIR)/packaging/share/kit-portals.conf,$(DESTDIR)$(DATADIR)/xdg-desktop-portal/kit-portals.conf,0644)
	install -d "$(DESTDIR)$(DATADIR)/dbus-1/services"
	sed "s|@BINDIR@|$(BINDIR)|g" \
		"$(ROOT_DIR)/packaging/share/org.freedesktop.impl.portal.desktop.bwliss.service.in" \
		> "$(DESTDIR)$(DATADIR)/dbus-1/services/org.freedesktop.impl.portal.desktop.bwliss.service"
	chmod 0644 "$(DESTDIR)$(DATADIR)/dbus-1/services/org.freedesktop.impl.portal.desktop.bwliss.service"
	$(call install_atomic,$(ROOT_DIR)/packaging/share/bwliss-files.desktop,$(DESTDIR)$(DATADIR)/applications/bwliss-files.desktop,0644)
	$(call install_atomic,$(ROOT_DIR)/packaging/share/bwliss-settings.desktop,$(DESTDIR)$(DATADIR)/applications/bwliss-settings.desktop,0644)
	$(call install_atomic,$(ROOT_DIR)/packaging/share/bwliss-screenshot.desktop,$(DESTDIR)$(DATADIR)/applications/bwliss-screenshot.desktop,0644)
	$(call install_atomic,$(ROOT_DIR)/packaging/share/icons/hicolor/scalable/apps/net.buwryy.BwlissFiles.svg,$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/net.buwryy.BwlissFiles.svg,0644)
	$(call install_atomic,$(ROOT_DIR)/packaging/share/icons/hicolor/scalable/apps/net.buwryy.BwlissConfigureSystem.svg,$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/net.buwryy.BwlissConfigureSystem.svg,0644)
	@if [[ -f "$(ROOT_DIR)/kit/LICENSE" ]]; then \
		install -d "$(DESTDIR)$(DATADIR)/licenses/bwliss"; \
		install -m 0644 "$(ROOT_DIR)/kit/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/bwliss/LICENSE-kitwm"; \
	fi
	@if [[ -f "$(ROOT_DIR)/libglint/NOTICE" ]]; then \
		install -d "$(DESTDIR)$(DATADIR)/licenses/bwliss"; \
		install -m 0644 "$(ROOT_DIR)/libglint/NOTICE" "$(DESTDIR)$(DATADIR)/licenses/bwliss/NOTICE-libglint"; \
	fi
	@if [[ -f "$(ROOT_DIR)/kit/assets/cursors/aosp-cursors/NOTICE" ]]; then \
		install -d "$(DESTDIR)$(DATADIR)/licenses/bwliss"; \
		install -m 0644 "$(ROOT_DIR)/kit/assets/cursors/aosp-cursors/NOTICE" "$(DESTDIR)$(DATADIR)/licenses/bwliss/NOTICE-aosp-cursors"; \
	fi

FONT_FILES := AlloVariable.ttf Figtree.ttf GoogleSansCode-VF.ttf GoogleSansCode-Italic-VF.ttf \
              MaterialSymbolsOutlined.ttf MaterialSymbolsRounded.ttf MaterialSymbolsSharp.ttf
FONT_NOTICES := OFL-Allo.txt OFL-Figtree.txt OFL-GoogleSansCode.txt \
                MaterialSymbols-LICENSE.txt MaterialSymbols-ATTRIBUTION.md

install-fonts:
	install -d "$(DESTDIR)$(DATADIR)/fonts/bwliss" "$(DESTDIR)$(DATADIR)/licenses/bwliss"
	cd "$(ROOT_DIR)/libglint/assets/fonts" && \
		install -m 0644 $(FONT_FILES) "$(DESTDIR)$(DATADIR)/fonts/bwliss/" && \
		install -m 0644 $(FONT_NOTICES) "$(DESTDIR)$(DATADIR)/licenses/bwliss/"
	@if [[ -z "$(DESTDIR)" && "$(PREFIX)" != /nix/* ]] && command -v fc-cache >/dev/null 2>&1; then \
		fc-cache -f "$(DATADIR)/fonts/bwliss"; \
	fi

install-defaults:
	install -d "$(DESTDIR)$(DATADIR)/bwliss/defaults"
	$(call install_atomic,$(ROOT_DIR)/configure-system/assets/defaults/preferences.json,$(DESTDIR)$(DATADIR)/bwliss/defaults/preferences.json,0644)
	$(call install_atomic,$(ROOT_DIR)/configure-system/assets/defaults/kit-config.py,$(DESTDIR)$(DATADIR)/bwliss/defaults/kit-config.py,0644)

install-wallpapers:
	install -d "$(DESTDIR)$(DATADIR)/wallpapers/bwliss"
	@for f in "$(ROOT_DIR)/packaging/share/wallpapers/"*; do \
		if [[ -f "$$f" ]]; then \
			install -m 0644 "$$f" "$(DESTDIR)$(DATADIR)/wallpapers/bwliss/$$(basename "$$f")"; \
		fi; \
	done

install-licenses:
	install -d "$(DESTDIR)$(DATADIR)/licenses/bwliss"
	@for repo in $(filter-out . kit,$(SUBREPOS)); do \
		install -m 0644 "$(ROOT_DIR)/$$repo/LICENSE" "$(DESTDIR)$(DATADIR)/licenses/bwliss/LICENSE-$$repo"; \
	done

install: install-shell install-kit install-icon-theme install-desktop install-fonts install-defaults install-wallpapers install-licenses

install-portal: install-shell
	"$(BINDIR)/bwliss-files" --portal

uninstall-portal:
	"$(BINDIR)/bwliss-files" --portal-off

restart:
	bash "$(ROOT_DIR)/scripts/rebuild-and-restart.sh" $(if $(filter debug,$(PROFILE)),--debug,)

status:
	@for repo in $(SUBREPOS); do \
		dir="$(ROOT_DIR)/$$repo"; \
		if [[ -d "$$dir/.git" ]]; then \
			out="$$(git -C "$$dir" status --short)"; \
			if [[ -n "$$out" ]]; then \
				printf "\n=== %s ===\n%s\n" "$$repo" "$$out"; \
			else \
				printf "=== %s (clean) ===\n" "$$repo"; \
			fi; \
		fi; \
	done

clean:
	$(ROOT_CARGO) clean
	$(KIT_CARGO) clean
	$(PRELOAD_CARGO) clean
	rm -rf "$(ROOT_TARGET)/pkgconfig"
