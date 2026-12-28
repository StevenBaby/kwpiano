## Export (MIDI / MP3 / WAV / MP4) (`export`)

- `export_get`: current export dialog state (format/output/options/running/progress/status/error/done).
- `export_open`: open the export dialog for the currently loaded song; `export_close` (only when no export is running).
- `export_set`: set format=`mp3|wav|mp4|midi`, output, sample_rate, wav_bits, mp3_kbps, mp4_res_idx/mp4 fps/mp4 bitrate, playback_speed, overwrite_existing, encoder(`builtin|ffmpeg`), render GPU, PPQN, etc.
- `export_start` (accepts options too; fails cleanly if the output exists and overwrite is not allowed), `export_cancel`.
- Encoder defaults to built-in; prefer hardware acceleration when available and fall back to CPU otherwise; encoder choice and hardware acceleration are separate dimensions.
