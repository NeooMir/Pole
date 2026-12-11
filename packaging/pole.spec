Name:           pole
Version:        1.4.0
Release:        1%{?dist}
Summary:        Pole educational programming environment (KuMir / Robot / Turtle)
License:        MIT
URL:            https://github.com/NeooMir/Pole

%if 0%{!?_project_root:1}
Source0:        %{url}/archive/refs/tags/v%{version}.tar.gz
Source1:        https://github.com/NeooMir/PyPole/archive/refs/tags/v1.1.0.tar.gz

BuildRequires:  clang
BuildRequires:  lld
BuildRequires:  meson
%if 0%{?suse_version}
BuildRequires:  ninja
BuildRequires:  gettext-tools
%else
BuildRequires:  ninja-build
BuildRequires:  gettext
%endif
BuildRequires:  desktop-file-utils
BuildRequires:  python3
BuildRequires:  rust
BuildRequires:  cargo
BuildRequires:  pkgconfig(gtk4)
BuildRequires:  pkgconfig(libadwaita-1)
%endif

%if !0%{?suse_version}
Requires:       gtk4 >= 4.10
Requires:       libadwaita >= 1.5
%endif
Requires:       python3

%description
Pole is a modern, lightweight educational IDE compatible with KuMir algorithmic
language and Python scripting, featuring Robot and Turtle performers, written in
Rust with GTK4 and Libadwaita.

%prep
%if 0%{!?_project_root:1}
%autosetup -n Pole-%{version}
rm -rf python
mkdir -p python
tar -xzf %{SOURCE1} -C python --strip-components=1
%endif

%build
%if 0%{!?_project_root:1}
export CC=clang
export CXX=clang++
%meson
%meson_build
%endif

%install
%if 0%{?_project_root:1}
mkdir -p %{buildroot}%{_bindir}
mkdir -p %{buildroot}%{_datadir}/applications
mkdir -p %{buildroot}%{_datadir}/metainfo
mkdir -p %{buildroot}%{_datadir}/icons/hicolor/scalable/apps
mkdir -p %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps
mkdir -p %{buildroot}%{_datadir}/licenses/pole

install -m 755 %{?_pole_bin:%{_pole_bin}}%{!?_pole_bin:%{_project_root}/target/release/pole} %{buildroot}%{_bindir}/pole
install -m 644 %{_project_root}/data/io.github.NeooMir.Pole.desktop.in %{buildroot}%{_datadir}/applications/io.github.NeooMir.Pole.desktop
install -m 644 %{_project_root}/data/io.github.NeooMir.Pole.metainfo.xml.in %{buildroot}%{_datadir}/metainfo/io.github.NeooMir.Pole.metainfo.xml
install -m 644 %{_project_root}/data/icons/hicolor/scalable/apps/io.github.NeooMir.Pole.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/
install -m 644 %{_project_root}/data/icons/hicolor/symbolic/apps/io.github.NeooMir.Pole-symbolic.svg %{buildroot}%{_datadir}/icons/hicolor/symbolic/apps/
install -m 644 %{_project_root}/LICENSE %{buildroot}%{_datadir}/licenses/pole/LICENSE
%else
%meson_install
: > py_files.list
for d in %{buildroot}%{_prefix}/lib*/python*/site-packages/pole %{buildroot}%{_prefix}/lib*/python*/site-packages/pypole; do
    if [ -d "$d" ]; then
        echo "${d#%{buildroot}}" >> py_files.list
    fi
done
%endif

%files %{!?_project_root:-f py_files.list}
%{_bindir}/pole
%{_datadir}/applications/io.github.NeooMir.Pole.desktop
%{_datadir}/metainfo/io.github.NeooMir.Pole.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/io.github.NeooMir.Pole.svg
%{_datadir}/icons/hicolor/symbolic/apps/io.github.NeooMir.Pole-symbolic.svg
%{_datadir}/licenses/pole/LICENSE
%if 0%{!?_project_root:1}
%{_datadir}/neomir/
%{_datadir}/pole/
%endif

%changelog
* Thu Dec 10 2026 NeoMir Team <contact@neomir.org> - 1.4.0-1
- Release version 1.4.0 with Jupyter support, KuMir VM fixes, customizable snippet shortcuts, and Plugin Keybindings API.

* Thu Nov 05 2026 NeoMir Team <contact@neomir.org> - 1.3.0-1
- Release version 1.3.0 with Welcome screen, Python IPC support and MIT license.
