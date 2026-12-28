## Export (MIDI / MP3 / WAV / MP4) (`export`)

- `export_get`：当前导出对话框状态（format/output/options/running/progress/status/error/done）。
- `export_open`：为当前已加载歌曲打开导出对话框；`export_close`（无任务运行时）。
- `export_set`：设置 format=`mp3|wav|mp4|midi`、output、sample_rate、wav_bits、mp3_kbps、mp4_res_idx/mp4 fps/mp4 bitrate、playback_speed、overwrite_existing、encoder(`builtin|ffmpeg`)、render GPU、PPQN 等。
- `export_start`（可同时传选项；输出已存在且未允许覆盖时会干净失败）、`export_cancel`。
- 编码器默认内置；逻辑上优先硬件加速，无硬件条件回退 CPU；编码器与硬件加速是不同维度。
