-- Example Hyprland config for clipy

-- Keybinds
hl.bind("SUPER + V", hl.dsp.exec_cmd("clipy"))

-- Windowrules
hl.window_rule({
  match = { class = "clipy", title = "Clipboard" },
  float = true,
  center = true
})
