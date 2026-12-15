-- 10-Band EQ: classic Winamp 10-band graphic equalizer (60 Hz - 16 kHz) with preamp.
--
-- Wired directly to the player's EQ window (bands, preamp, power switch, and presets),
-- while also participating in the DSP effects rack as a standard reorderable effect.
--
-- Design highlights:
--   * Preamp gain (-12 to +12 dB) ahead of the ten peaking bands.
--   * Classic Winamp 10-band center frequencies:
--       60, 170, 310, 600, 1000, 3000, 6000, 12000, 14000, 16000 Hz.
--   * Nyquist-matched peaking biquads (`design = "matched"`, Q = 1.2) with automatic
--     unity bypass on flat bands; bands above 0.45 * sampleRate are omitted on
--     low-rate streams.
--   * Includes Flat plus all 17 classic Winamp factory presets.

plugin {
  id      = "nl.mattix.andamp.eq_10",
  name    = "10-Band EQ",
  version = "1.0.0",
  author  = "Alpaca",
  about   = "Classic 10-band graphic equalizer (60 Hz - 16 kHz) with preamp, wired to the player's EQ window.",
}

local preamp = param.number {
  id = "preamp", name = "Preamp", min = -12, max = 12, default = 0,
  unit = "db", display = { decimals = 1 }, smooth = 15,
  help = "Broadband input gain (-12 to +12 dB) applied before the 10 EQ bands.",
}

local b01 = param.number { id = "b01", name = "60 Hz",  min = -12, max = 12, default = 0, unit = "db", display = { decimals = 1 }, smooth = 15, help = "Band 1 (60 Hz): sub-bass weight and kick thump." }
local b02 = param.number { id = "b02", name = "170 Hz", min = -12, max = 12, default = 0, unit = "db", display = { decimals = 1 }, smooth = 15, help = "Band 2 (170 Hz): bass body and warmth." }
local b03 = param.number { id = "b03", name = "310 Hz", min = -12, max = 12, default = 0, unit = "db", display = { decimals = 1 }, smooth = 15, help = "Band 3 (310 Hz): low-mid fullness and mud control." }
local b04 = param.number { id = "b04", name = "600 Hz", min = -12, max = 12, default = 0, unit = "db", display = { decimals = 1 }, smooth = 15, help = "Band 4 (600 Hz): midrange body and boxiness." }
local b05 = param.number { id = "b05", name = "1 kHz",  min = -12, max = 12, default = 0, unit = "db", display = { decimals = 1 }, smooth = 15, help = "Band 5 (1 kHz): vocal core and instrument presence." }
local b06 = param.number { id = "b06", name = "3 kHz",  min = -12, max = 12, default = 0, unit = "db", display = { decimals = 1 }, smooth = 15, help = "Band 6 (3 kHz): vocal clarity and attack." }
local b07 = param.number { id = "b07", name = "6 kHz",  min = -12, max = 12, default = 0, unit = "db", display = { decimals = 1 }, smooth = 15, help = "Band 7 (6 kHz): treble crispness and sibilance." }
local b08 = param.number { id = "b08", name = "12 kHz", min = -12, max = 12, default = 0, unit = "db", display = { decimals = 1 }, smooth = 15, help = "Band 8 (12 kHz): brilliance and cymbal shimmer." }
local b09 = param.number { id = "b09", name = "14 kHz", min = -12, max = 12, default = 0, unit = "db", display = { decimals = 1 }, smooth = 15, help = "Band 9 (14 kHz): top-end sparkle." }
local b10 = param.number { id = "b10", name = "16 kHz", min = -12, max = 12, default = 0, unit = "db", display = { decimals = 1 }, smooth = 15, help = "Band 10 (16 kHz): ultra-high air." }

local BANDS = { b01, b02, b03, b04, b05, b06, b07, b08, b09, b10 }
local FREQS = { 60.0, 170.0, 310.0, 600.0, 1000.0, 3000.0, 6000.0, 12000.0, 14000.0, 16000.0 }

ui {
  group("Preamp", {
    slider(preamp),
  }),
  group("10-Band Graphic EQ (60 Hz - 16 kHz)", {
    row({
      fader(b01, { label = "60" }),
      fader(b02, { label = "170" }),
      fader(b03, { label = "310" }),
      fader(b04, { label = "600" }),
      fader(b05, { label = "1k" }),
      fader(b06, { label = "3k" }),
      fader(b07, { label = "6k" }),
      fader(b08, { label = "12k" }),
      fader(b09, { label = "14k" }),
      fader(b10, { label = "16k" }),
    }, { help = "Drag vertically (Shift = fine), scroll to nudge, double-click any band to reset." }),
  }),
}

-- Converts Winamp's 0..63 slider scale (32 = 0 dB) into -12..+12 dB rounded to 0.1 dB.
local function wdb(v)
  local raw = (v - 32) * 12.0 / 32.0
  local rounded = math.floor(raw * 10.0 + 0.5) / 10.0
  if rounded == 0 then return 0 end
  return rounded
end

local function winampPreset(pre, bands)
  local v = { preamp = wdb(pre) }
  for i = 1, 10 do
    v[string.format("b%02d", i)] = wdb(bands[i] or 32)
  end
  return v
end

presets {
  { name = "Flat",                       values = winampPreset(32, { 32, 32, 32, 32, 32, 32, 32, 32, 32, 32 }) },
  { name = "Classical",                  values = winampPreset(32, { 32, 32, 32, 32, 32, 32, 19, 19, 19, 15 }) },
  { name = "Club",                       values = winampPreset(32, { 32, 32, 37, 41, 41, 41, 37, 32, 32, 32 }) },
  { name = "Dance",                      values = winampPreset(32, { 47, 43, 35, 31, 31, 21, 19, 19, 31, 31 }) },
  { name = "Laptop speakers/headphones", values = winampPreset(32, { 39, 49, 40, 25, 27, 34, 39, 47, 52, 55 }) },
  { name = "Large hall",                 values = winampPreset(32, { 48, 48, 41, 41, 32, 23, 23, 23, 32, 32 }) },
  { name = "Party",                      values = winampPreset(32, { 43, 43, 32, 32, 32, 32, 32, 32, 43, 43 }) },
  { name = "Pop",                        values = winampPreset(32, { 28, 39, 43, 44, 40, 29, 27, 27, 28, 28 }) },
  { name = "Reggae",                     values = winampPreset(32, { 32, 32, 30, 21, 32, 42, 42, 32, 32, 32 }) },
  { name = "Rock",                       values = winampPreset(32, { 44, 39, 22, 18, 25, 38, 46, 49, 49, 49 }) },
  { name = "Soft",                       values = winampPreset(32, { 39, 34, 29, 27, 29, 38, 45, 47, 49, 51 }) },
  { name = "Ska",                        values = winampPreset(32, { 27, 23, 24, 30, 38, 41, 46, 47, 49, 47 }) },
  { name = "Full Bass",                  values = winampPreset(32, { 47, 47, 47, 41, 34, 24, 17, 14, 13, 13 }) },
  { name = "Soft Rock",                  values = winampPreset(32, { 38, 38, 35, 30, 24, 22, 25, 30, 36, 46 }) },
  { name = "Full Treble",                values = winampPreset(32, { 15, 15, 15, 24, 36, 49, 57, 57, 57, 59 }) },
  { name = "Full Bass & Treble",         values = winampPreset(32, { 43, 41, 32, 19, 23, 34, 45, 49, 51, 51 }) },
  { name = "Live",                       values = winampPreset(32, { 23, 32, 38, 40, 41, 41, 38, 36, 36, 35 }) },
  { name = "Techno",                     values = winampPreset(32, { 44, 41, 32, 22, 23, 32, 44, 47, 47, 46 }) },
}

local BAND_Q = 1.2
local NYQUIST_GUARD = 0.45

function build(g, ctx)
  local maxHz = ctx.sampleRate * NYQUIST_GUARD
  local out = {}
  for ch = 0, ctx.channels - 1 do
    local sig = g.gain { input = g.input(ch), db = preamp }
    for i = 1, 10 do
      if FREQS[i] < maxHz then
        sig = g.biquad {
          input = sig,
          kind = "peaking",
          design = "matched",
          freq = FREQS[i],
          q = BAND_Q,
          gainDb = BANDS[i],
        }
      end
    end
    out[ch] = sig
  end
  return out
end
