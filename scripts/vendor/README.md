# vendor

- `echarts.min.js`：Apache ECharts **5.5.1**（Apache-2.0），取自
  `https://cdn.jsdelivr.net/npm/echarts@5.5.1/dist/echarts.min.js`，
  sha256 `e84270bd0cd5bdf60fefc26d00c2a391cb2e81f4d26a7a9ee16185a54773a3cf`。
- 用途：`scripts/ai_chain_report.py` 生成的全链进度页与单次训练页用它画训练曲线。
  生成页面时会把这份文件复制到页面同目录的 `vendor/`，页面用相对路径加载，
  不依赖外网。
- 升级：替换文件后同步更新上面的版本号与 sha256，再在页面里核对渲染结果。
