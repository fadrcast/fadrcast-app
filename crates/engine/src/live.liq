# SPDX-License-Identifier: AGPL-3.0-only

# A person on air takes over at once, and gives the air back when they leave.
settings.harbor.bind_addrs := [{bind}]
def allowed(who) =
  try
    response = http.post(
      timeout=10.,
      data=json.stringify({user=who.user, password=who.password}),
      "#{control}/live"
    )
    response.status_code == 200 and string.trim(response) == "yes"
  catch _ do
    false
  end
end
live = input.harbor(id="live", port={port}, auth=allowed, buffer=3., max=15., timeout=10., {mount})
live.on_connect(synchronous=false, fun (_) -> report("live_started", []))
live.on_disconnect(synchronous=false, fun () -> report("live_stopped", []))
live = metadata.map(fun (_) -> [("fadrcast_kind", "live"), ("fadrcast_id", "")], live)
def fade_to(_, new) =
  fade.in(duration=1., new)
end
radio = fallback(id="on_air", track_sensitive=false, transitions=[fade_to, fade_to], [live, radio])
