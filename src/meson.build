cargo_bin = find_program('cargo', required: true)

sources = files(
  'main.rs',
  'robot.rs',
  'lang/mod.rs',
  'lang/token.rs',
  'lang/ast.rs',
  'lang/parser.rs',
  'lang/python_runtime.rs',
  'lang/vm.rs',
  'plugins/mod.rs',
  'plugins/engine.rs',
  'plugins/ipc.rs',
  'ui/mod.rs',
  'ui/app_window.rs',
  'ui/editor_view.rs',
  'ui/field_view.rs',
  'ui/console_view.rs',
  'ui/keybindings.rs',
  'ui/settings_dialog.rs',
  'ui/theme.rs',
  'ui/i18n.rs',
  'ui/vim_mode.rs',
  'ui/turtle_view.rs',
  'ui/blocks_view.rs',
  'ui/docs_window.rs',
  'ui/welcome_view.rs',
)

bin_ext = host_machine.system() == 'windows' ? '.exe' : ''
buildtype = get_option('buildtype')
is_release_profile = buildtype in ['release', 'debugoptimized', 'minsize']

cargo_build = custom_target(
  'cargo-build',
  build_by_default: true,
  build_always_stale: true,
  input: sources,
  output: meson.project_name() + bin_ext,
  console: true,
  install: true,
  install_dir: bindir,
  command: [
    cargo_script,
    meson.project_source_root(),
    meson.project_build_root(),
    '@OUTPUT@',
    buildtype,
    meson.project_name(),
  ],
)

cargo_test_args = [
  'test',
  '--manifest-path', meson.project_source_root() / 'Cargo.toml',
  '--target-dir', meson.project_build_root() / 'target',
]
if is_release_profile
  cargo_test_args += ['--release']
endif

cargo_test_env = environment()
if fs.exists(meson.project_source_root() / 'cargo' / 'config.toml')
  cargo_test_env.set('CARGO_HOME', meson.project_source_root() / 'cargo')
  cargo_test_args += ['--offline']
elif fs.is_dir(meson.project_source_root() / 'cargo-home')
  cargo_test_env.set('CARGO_HOME', meson.project_source_root() / 'cargo-home')
endif

test(
  'Cargo unit tests',
  cargo_bin,
  args: cargo_test_args,
  env: cargo_test_env,
  depends: cargo_build,
  timeout: 300,
)
