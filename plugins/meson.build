plugins_install_dir = datadir / 'neomir' / 'plugins'

# Built-in turtle plugin
if fs.is_dir('turtle')
  install_data(
    'turtle/plugin.json',
    install_dir: plugins_install_dir / 'turtle',
  )
endif

# Example Python plugin
if fs.is_dir('example-plugin/example')
  install_data(
    'example-plugin/example/plugin.json',
    install_dir: plugins_install_dir / 'example',
  )
  install_data(
    'example-plugin/example/example_plugin.py',
    install_dir: plugins_install_dir / 'example',
    install_mode: 'rwxr-xr-x',
  )
endif
