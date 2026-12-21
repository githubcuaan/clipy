-- Example Hyprland config for clipy

-- Keybinds
hl.bind("SUPER + V", hl.dsp.exec_cmd("clipy"))

-- Record when and from which app each entry is copied (shown in the preview)
hl.on("hyprland.start", function()
  hl.exec_cmd("clipy --watch")
end)

-- Windowrules
hl.window_rule({
  match = { class = "clipy", title = "Clipboard" },
  float = true,
  center = true
})
