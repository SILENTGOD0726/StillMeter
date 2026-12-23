# StillMeter 双角表盘

<img src="needle.png" width="112" alt="墨绿色表盘、朱红双角、金色指针和星芒">

v3.0 延续开弧表盘和墨绿底色，加入取意于庄方宜的朱红双角与金色束饰。双角、刻度弧、指针和星芒都由 [make_icon.py](make_icon.py) 用几何路径绘制，未嵌入角色原图或本机头像。16、20、24 像素版本省略星芒和束饰，放大指针与双角。

在装有 PyMuPDF、Pillow 的环境中，从仓库根目录运行 `python assets/make_icon.py`。脚本生成 [SVG](needle.svg)、[PNG](needle.png) 和 [ICO](needle.ico)，并检查 ICO 的 16、20、24、32、40、48、64、256 像素图层。程序和安装器使用 ICO，应用内默认头像使用 PNG。托盘数字图标单独绘制。

用户目录中的 `portrait.png` 只影响本机侧栏。美术不在 MIT 授权范围内，详见 [许可与美术](../README.md#许可与美术)。
