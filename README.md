<div align="center">

<img src="icon.svg" width="96" alt="图标">

# 文件夹思维导图

**把电脑里的文件夹，一键变成一张会自动更新的思维导图。**

Windows 桌面小工具 · 单个 exe 双击即用 · 液态玻璃风格界面 · 只读，不会改动你的任何文件

[⬇️ 下载最新版](../../releases/latest) · [使用说明](使用说明.md)

</div>

![浅色模式](docs/screenshot-light.png)

## 能做什么

- 🗺 **思维导图浏览**：文件夹层层展开，每个分支一种颜色，几万个文件也流畅
- 🔄 **自动同步**：新增、删除、修改文件，几秒内导图就会更新，并用圆点标出变化
- 🔍 **搜索**：多个关键词用空格分开，结果在导图里高亮，按 Enter 直接跳过去
- 📂 **随时切换文件夹**：系统选择框、粘贴路径、最近使用列表，三种方式都行
- 🧹 **整理助手**：各文件夹大小、疑似重复文件（同名同大小）、空文件夹一目了然
- 🖱 **双击打开**：双击文件用默认程序打开，双击文件夹在资源管理器中定位
- 🌗 **浅色 / 深色模式**：跟随 Windows 系统设置

![深色模式与切换文件夹](docs/screenshot-dark.png)

## 下载与使用

1. 到 [Releases](../../releases/latest) 下载 `FolderMindMap-…-windows-x64.exe`
2. 放到任意文件夹，双击运行，选择要显示的文件夹即可

> **系统要求**：Windows 10 / 11（需要 WebView2，Win11 自带，Win10 一般也已安装）。
>
> **第一次运行出现“Windows 已保护你的电脑”？** 这是因为程序没有购买代码签名证书，不是病毒。
> 点 **更多信息 → 仍要运行** 即可。源代码全部公开在本仓库，可以自行检查或编译。

程序会在 exe 旁边生成 `settings.json`，记录当前文件夹和最近使用的文件夹。

## 从源代码编译

本项目使用 [Tauri 2](https://tauri.app/)（Rust 后台 + 网页界面）。

```bash
# 需要 Rust 和 Node.js
npx @tauri-apps/cli@2 icon icon.svg
npx @tauri-apps/cli@2 build --no-bundle
# 生成 src-tauri/target/release/folder-mindmap.exe
```

不想在本机安装 Rust 的话，fork 本仓库后 GitHub Actions 会自动在云端编译，在 Actions 页面下载即可。

| 位置 | 内容 |
| --- | --- |
| `src-tauri/src/main.rs` | 扫描文件夹、监视变化、打开文件、切换文件夹 |
| `ui/index.html` | 界面（思维导图绘制、搜索、侧栏） |
| `.github/workflows/build.yml` | 云端编译；推送 `v*` 标签时自动发布 Release |

## 许可证

[MIT](LICENSE)
