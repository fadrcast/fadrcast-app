# SPDX-License-Identifier: AGPL-3.0-only
# Nobody hears anything any more: a silent file, a DJ whose microphone is off, or nothing to play.
radio = blank.detect(id="silence", max_blank={seconds}, threshold=-50., radio)
radio.on_blank(synchronous=false, fun () -> report("silence_started", []))
radio.on_noise(synchronous=false, fun () -> report("silence_stopped", []))
