local device_info = require ("device-info-cache")

SimpleEventHook {
  name = "tillyos/magneton-mic-default",
  after = { "device/find-best-routes", "device/apply-route-props" },
  before = { "device/apply-routes" },
  interests = {
    EventInterest {
      Constraint { "event.type", "=", "select-routes" },
    },
  },
  execute = function (event)
    local device = event:get_subject ()
    if device.properties ["api.alsa.card.name"] ~= "sof-mt8186_rt1019_rt5682s" then
      return
    end

    local info = device_info:get_device_info (device)
    local routes = event:get_data ("selected-routes")
    if not info or not routes then
      return
    end

    for id, encoded in pairs (routes) do
      local route = Json.Raw (encoded):parse ()
      local selected = device_info.find_route_info (info, route)
      if selected and selected.direction == "Input" and selected.name == "[In] Mic" then
        local props = route.props or {}
        if not props.channelVolumes then
          -- CRAS targets -6 dBFS with this board's -25 dBFS/Pa microphone.
          local gain = 10 ^ (19 / 20)
          props.channelVolumes = Json.Array { gain, gain }
          if props.channelMap then
            props.channelMap = Json.Array (props.channelMap)
          end
          if props.iec958Codecs then
            props.iec958Codecs = Json.Array (props.iec958Codecs)
          end
          route.props = Json.Object (props)
          routes[id] = Json.Object (route):to_string ()
          event:set_data ("selected-routes", routes)
        end
      end
    end
  end,
}:register ()
