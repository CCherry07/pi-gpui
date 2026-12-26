# Pi Code in Simplified Chinese. The source of every text is en.ftl next to this file;
# a text that is missing here is shown in English.
#
# Keep the ids and the { $names } as they are. Shortcuts are written the macOS
# way (⌘⇧R); on Linux and Windows the app shows them as Ctrl+Shift+R.

# The name of this language, in the language itself.
language-name = 简体中文

## The menu bar

menu-about = 关于 Pi Code
menu-check-for-updates = 检查更新…
menu-settings = 设置…
menu-services = 服务
menu-hide = 隐藏 Pi Code
menu-hide-others = 隐藏其他
menu-show-all = 全部显示
menu-quit = 退出 Pi Code
menu-file = 文件
menu-new-session = 新建会话
menu-close-session = 关闭会话
menu-reload-sessions = 重新加载项目的会话
menu-reload-all-sessions = 重新加载所有会话
menu-add-project = 添加项目…
menu-search-sessions = 搜索会话…
menu-edit = 编辑
menu-undo = 撤销
menu-redo = 重做
menu-cut = 剪切
menu-copy = 复制
menu-paste = 粘贴
menu-select-all = 全选
menu-find = 查找…
menu-find-next = 查找下一个
menu-find-previous = 查找上一个
menu-view = 显示
menu-left-panel = 左侧面板
menu-right-panel = 右侧面板
menu-files = 文件
menu-changes = 更改
menu-session-tree = 会话树
menu-change-model = 切换模型
menu-toggle-details = 展开或折叠步骤详情
menu-bigger-text = 放大文字
menu-smaller-text = 缩小文字
menu-default-text-size = 默认文字大小
menu-enter-full-screen = 进入全屏幕
menu-window = 窗口
menu-minimize = 最小化
menu-zoom = 缩放

## The title bar

titlebar-working = 运行中
titlebar-ready = 就绪
titlebar-stopped = 已停止
titlebar-settings = 设置
titlebar-search = 搜索
titlebar-session-tree = 会话树
titlebar-collapse-step-details = 折叠步骤详情
titlebar-expand-step-details = 展开步骤详情
titlebar-settings-and-more = 设置及更多
titlebar-left-panel = 左侧面板
titlebar-right-panel = 右侧面板
titlebar-downloading = 正在下载 { $version }
titlebar-restart-to-update = 重启以更新
titlebar-downloaded = Pi Code { $version } 已下载
titlebar-dismiss = 忽略
titlebar-minimize = 最小化
titlebar-restore = 还原
titlebar-maximize = 最大化
titlebar-close = 关闭

## The side panels

panel-projects = 项目
panel-files = 文件
panel-changes = 更改

## Tabs and the sidebar

hub-empty-no-projects = 添加一个项目文件夹即可开始
hub-empty-no-session = 在左侧选择一个会话，或新建一个
hub-add-project = 添加项目
hub-new-session = 新建会话
hub-close-question = 关闭“{ $title }”？
hub-close-about = pi 仍在这个会话中工作。关闭会话会停止运行，会话本身会保留。
hub-close = 关闭
hub-stop-pi = 停止 pi
hub-stop-question = 停止“{ $title }”中的 pi？
hub-stop = 停止
hub-cancel = 取消
hub-projects-not-saved = 无法保存项目列表：{ $error }
hub-close-all-sessions = 关闭所有会话
hub-settings = 设置
hub-close-settings = 关闭设置
hub-close-session = 关闭会话
hub-close-file = 关闭文件
hub-search-sessions = 搜索会话
# The menu of a side panel.
hub-move-to-the-left = 移到左侧
hub-move-to-the-right = 移到右侧
hub-hide-panel = 隐藏面板
hub-check-for-updates = 检查更新
hub-about = 关于 Pi Code
hub-quit = 退出
hub-reload-project = 重新加载这个项目的会话
hub-remove-while-running = 正在运行：请先停止
hub-remove-project = 从列表中移除
hub-hide-hidden-sessions = 收起已隐藏的会话
hub-no-sessions-yet = 还没有会话
hub-loading-sessions = 正在加载会话…
# The "…" button on a session of the sidebar.
hub-more = 更多
# The eye button on a session of the sidebar.
hub-show-hidden-toggle = 显示
hub-hide-toggle = 隐藏
hub-move-to-trash = 移到废纸篓
hub-rename = 重命名
hub-show-session = 显示会话
hub-hide-session = 隐藏会话
hub-delete-menu = 删除…
hub-session-name = 会话名称
hub-pi-not-ready = pi 还没准备好，请稍后再试。
# { $holder } is the name of another program, or the text of hub-another-app.
hub-rename-open-elsewhere = 这个会话已在{ $holder }中打开。请在那里重命名，或先把它关闭。
hub-could-not-rename = 无法重命名会话：{ $error }
hub-close-all-about = 关闭会停止运行，会话本身会保留。
hub-close-all = 全部关闭
hub-delete-question = 删除“{ $title }”？
hub-delete-about = 会话文件会移到废纸篓，之后仍可从那里恢复。
hub-delete-confirm = 删除
hub-delete-open-elsewhere = 这个会话已在{ $holder }中打开。请先在那里关闭它。
hub-could-not-delete = 无法删除会话：{ $error }
hub-hidden-sessions = { $count } 个隐藏的会话
hub-close-all-question = pi 正在 { $count } 个会话中工作。仍要全部关闭吗？

## Notices and questions of the window

hub-up-to-date = Pi Code { $version } 已是最新版本。
hub-update-ready = Pi Code { $version } 已就绪：请点按标题栏中的“重启以更新”。
hub-update-available = Pi Code { $version } 可以更新了：点按左侧面板底部的提示，查看更新内容并下载。
hub-update-failed = 更新失败：{ $error }
hub-updated = 已更新到 Pi Code { $version }（原版本 { $previous }）。
hub-restart-question = pi 仍在工作。仍要重启吗？
hub-restart-about = 正在进行的工作会停止，会话本身已保存。
hub-restart = 重启
hub-reload = 重新加载
hub-plugin-needs-session = 请先打开一个会话：插件没有地方插入文本。
# A pi-gpui:// link that points to a folder that is gone.
hub-link-no-project = 无法打开 { $url }：没有这个项目文件夹。
# The button of the folder picker.
hub-add = 添加
hub-picker-failed = 无法打开文件夹选择器：{ $error }
hub-project-still-running = “{ $project }”中仍有工作在运行。请先停止，再移除项目。
hub-add-a-project-first = 请先添加一个项目。
hub-another-app = 其他应用
hub-open-elsewhere = 这个会话已在{ $holder }中打开。请先在那里关闭它：pi 不会防止两个程序同时写入同一个会话文件。
hub-pi-being-checked = 仍在检查 pi，请稍后再试。
hub-pi-not-ready-steps = pi 还没准备好：请查看主区域中的步骤。
hub-reload-question = pi 正在 { $count } 个会话中工作。仍要重新加载吗？
hub-reloaded = 已重新加载 { $count } 个会话。

## When pi is missing, too old or too new

setup-checking-pi = 正在检查 pi…
# The chip at the bottom of the sidebar.
setup-chip-not-installed = 未安装 pi
setup-chip-did-not-start = pi 未能启动
setup-chip-update-needed = pi { $version } · 需要更新
setup-chip-not-supported = pi { $version } · 暂不支持
setup-install-title = 安装 pi 即可开始
setup-install-about = Pi Code 是 pi 编程智能体的窗口。pi 只需安装一次，模型、扩展和会话都与终端共用。
setup-update-title = 更新 pi
setup-update-about = 已安装 pi { $version }。本应用需要 pi { $needed } 或更高版本。
setup-newer-title = pi { $major }.{ $minor } 比本应用新
setup-newer-about = 这个版本的 Pi Code 支持 pi { $major }.x。更新版本的应用可能支持 pi { $installed }。
setup-failed-title = 无法启动 pi
setup-failed-about = 找到了 pi，但 `pi --version` 没有响应。
setup-copy = 复制
setup-check-again = 再次检查
setup-checks-on-return = 回到应用时也会再次检查
# Above a command to copy.
setup-installer = 安装脚本
setup-npm = 或使用 npm（Node.js 22.19+）
setup-pi-documentation = pi 文档
setup-unusual-place = 安装在不常见的位置？请把 PI_EXECUTABLE 设为它的路径，然后重新打开应用。
setup-run-in-a-terminal = 在终端中运行
setup-update-with-npm = 是用 npm 安装的？请再运行一次 npm install 命令。
setup-found = 找到 { $program }
setup-check-for-updates = 检查更新
setup-check-pi-again = 再次检查 pi
setup-found-version = 在 { $program } 找到 pi { $version }
setup-error = 错误
setup-needs-node = pi 需要同一 PATH 中有 Node.js 22.19 或更高版本。

## Chat

chat-message-placeholder = 给 pi 发消息…
# The name of a pasted picture in the message field.
attachment-image = 图片 { $number }
chat-link-checking = 正在检查 { $session }
chat-link-open = 打开 { $session }
chat-link-project-missing = 项目 { $project } 不在侧边栏中
chat-link-add-project = 这个会话属于 { $folder }。把该项目添加到侧边栏，就能在这里打开它。
chat-link-current = 这就是你当前所在的会话
chat-new-session = 新建会话
chat-could-not-start = 无法启动 { $program }：{ $error }
chat-pi-is-not-connected = pi 未连接
chat-unrecognized-line-from-pi = 无法识别 pi 的输出：{ $line }
chat-run-stopped = 运行已停止。
chat-retry = 重试 { $attempt }/{ $attempts }：{ $error }
chat-retries-did-not-help = 重试无效
chat-compaction-failed = 压缩失败
chat-extension-error = 扩展 { $extension } 出错：{ $error }
chat-unknown-error = 未知错误
chat-go-back-not-in-tree = 无法跳转：这条消息不在 pi 的会话树中。
# What /session prints. { $context } is one of the two lines after this one.
chat-info =
    会话：{ $file }
    消息：你发了 { $from_you } 条，回答 { $answers } 条，工具调用 { $tool_calls } 次。
    Token：输入 { $input }，输出 { $output }，缓存读取 { $cache_read }。
    费用：${ $cost }。
    { $context }
chat-info-not-saved = 尚未保存
chat-info-context = 上下文：{ $tokens } / { $window }（{ $percent }%）。
chat-info-context-unknown = 上下文：下一次回答后才能知道。
chat-copied-the-last-answer = 已复制最后一条回答。
chat-nothing-to-copy = 还没有可复制的回答。
chat-exported-to = 已导出到 { $path }
chat-wait-to-clone = 请等 pi 空闲后再克隆。
chat-name-usage = 用法：/name <新的会话名称>
chat-wait-to-compact = 请等 pi 完成后再压缩。
chat-wait-to-move = 请等 pi 空闲后再在会话树中跳转。
chat-move-needs-extension = 在会话树中跳转需要本应用的 pi 扩展，但它无法写入应用数据文件夹。
chat-fork-not-a-point = 无法分叉：pi 没有把这条消息列为分叉点。
chat-fork-cancelled = 有扩展取消了分叉。
chat-search-models = 搜索模型…
chat-unknown-status = 状态未知
chat-pi-exited = pi 已退出（{ $status }）。
chat-status-forking = 正在分叉…
chat-status-moving = 正在会话树中跳转…
chat-status-compacting = 正在压缩上下文…
chat-status-loading = 正在加载历史…
chat-status-sending = 正在发送…
chat-status-waiting = 正在等待你的回答…
chat-status-running = 正在运行 { $tool }…
chat-status-writing = 正在输出…
chat-status-thinking = 正在思考…
chat-status-working = 正在工作…
chat-model = 模型
chat-restart-pi = 重启 pi
chat-steering-message = 引导消息
chat-live-log = 实时日志
chat-full-log = 完整日志
chat-summary-branch = 你所离开的分支的摘要
chat-summary-compacted = 上下文已压缩
chat-summary-stopped = 压缩已停止
chat-summary-failed = 压缩失败：{ $reason }
chat-summary-tokens = { $before } → { $after } token
chat-summary-from-tokens = 原有 { $before } token
chat-fork-from-this-message = 从这条消息分叉
chat-fork-after-this-turn = 在这一轮之后分叉
chat-go-back-to-message = 回到这条消息并编辑
chat-go-back-to-this-answer = 回到这条回答
chat-loading-models = 正在加载模型…
chat-no-models-match = 没有匹配的模型
chat-thinking-level = 思考
chat-change-model = 切换模型
chat-to-stop = 停止
# Next to the keys, like "to stop": the message waits until pi is done.
chat-to-queue = 加入队列
chat-steer-the-run = 引导当前运行
chat-queued-header = 排队中 ({ $count })
# After a run was stopped or failed: nothing is sent by itself until then.
chat-queue-held = 排队中 ({ $count })，将在你的下一条消息之后发送
chat-queue-steer-now = 立即插话引导
chat-queue-send-now = 立即发送
chat-queue-edit = 编辑排队消息
chat-queue-remove = 从队列移除
chat-send = 发送
chat-bash-already-running = 已有一条 Shell 命令正在运行，请先按 Esc 停止。
chat-bash-cancelled = 命令已取消。
chat-bash-exit-code = 退出代码 { $code }
chat-run-shell-command = 运行 Shell 命令
chat-stop = 停止
chat-compact-context = 压缩上下文
chat-attach-files = 附加文件或文件夹
chat-attach-prompt = 附加
chat-loading-session-history = 正在加载会话历史…
chat-ready = 就绪
chat-empty-hint = 在下方描述任务，按 Enter 发送给 pi。
chat-provider-error = 提供商出错
chat-response-interrupted = 回答已中断。
chat-hide-output = 隐藏输出
chat-show-output = 显示输出
chat-hide-details = 隐藏详情
chat-show-details = 显示详情
chat-show-in-full = 查看完整内容
chat-hide-summary = 隐藏摘要
chat-show-summary = 显示摘要
chat-hide-thought = 隐藏思考
chat-show-thought = 显示思考
chat-open-file = 打开文件
# Under the first lines of a tool's output.
chat-more-lines = … 还有 { $count } 行
# Above the last lines of a tool's output.
chat-earlier-lines = … 前面还有 { $count } 行
# How fast an answer was written: "48 tok/s", "1.2k tokens in 25.7 s".
chat-speed-rate = { $rate } token/秒
chat-speed-detail = { $seconds } 秒输出 { $tokens } token
chat-usage-card-title = 用量
chat-usage-card-input = 输入 Token
chat-usage-card-output = 输出 Token
chat-usage-card-cache-read = 缓存读取
chat-usage-card-cache-hit = 缓存命中率
chat-usage-card-total = 总 Token
chat-usage-card-ttft = 首个 Token 时间
chat-usage-card-duration = 总耗时
chat-usage-card-tps = Token/秒
chat-usage-card-ms = { $ms } ms
chat-usage-card-seconds = { $seconds } 秒
chat-copy-code = 复制代码
chat-copy-as-markdown = 复制为 Markdown
chat-copy-message = 复制消息
# Inside "Retry 2/3: …" when pi gives no reason.
chat-provider-error-short = 提供商出错

## Chat: the command menu, the session tree and the context ring

chat-select = 选择
chat-complete = 补全
chat-run = 运行
chat-add-the-skill = 添加技能
chat-add-the-file = 添加文件
chat-loading-files = 正在加载文件…
chat-close = 关闭
chat-loading-the-session-tree = 正在加载会话树…
chat-tree-empty = 这里还是空的：请先发送一条消息。
chat-your-message = 你的消息
chat-answer = 回答
chat-compaction-summary = 压缩摘要
chat-branch-summary = 分支摘要
chat-session-tree = 会话树
# Under the title: "12 entries, 2 branch points".
chat-tree-summary = { $entries ->
   *[other] { $entries } 条记录
}，{ $branches ->
    [0] 没有分支
   *[other] { $branches } 个分支点
}
chat-move = 移动
chat-branches = 分支
chat-go-here = 跳到这里
chat-go-here-summarize = 跳到这里，并为离开的分支生成摘要
chat-fork-into-a-new-session = 分叉为新会话
chat-context-compacted = 上下文已压缩
chat-branch-summary-of = 分支摘要：{ $text }
# Who wrote an entry of the tree.
chat-tree-you = 你
# A mark on the entry of the tree the session is at.
chat-tree-current = 当前
chat-context-used = 上下文已用 { $percent }%
chat-context-usage = 上下文用量
chat-context-used-of = 已用 { $percent }% · { $tokens } / { $window } token
chat-context-known-later = 下一次回答后才能知道 · { $window } token
chat-unknown-for-this-model = 这个模型的数值未知
chat-compacts-automatically-at = 用到 { $percent }% 时自动压缩
chat-automatic-compaction-is-off = 自动压缩已关闭
chat-context-window = 上下文窗口
chat-context-budget = 上下文构成
chat-budget-system-prompt = 系统提示词
chat-budget-system-tools = 内置工具
chat-budget-mcp-tools = MCP 工具
chat-budget-skills = 技能
chat-budget-memory-files = 记忆文件
chat-budget-messages = 对话消息
chat-budget-reserve = 压缩预留
chat-budget-free = 剩余空间
chat-last-turn = 上一轮
chat-cache-share = { $percent }% 来自缓存
chat-expires-in = 过期倒计时
# Instead of the time left, in "Expires in".
chat-cache-expired = 已过期
chat-prompt-cache = 提示词缓存
chat-plan-limits = 套餐限额
# { $time } is one of the "until" texts below: "3 hr 25 min".
chat-resets-in = { $time }后重置
# { $limit } is one of the "limit" texts below: "weekly limit".
chat-limit-used = { $limit }已用 { $percent }%
chat-last-answer = 最后一条回答
chat-speed = 速度
chat-written = 输出
chat-this-session = 本会话
chat-input-output = 输入 / 输出
chat-cache-read-write = 缓存读取 / 写入
chat-cost = 费用
chat-subscription = 订阅

## Chat: the commands after "/"

# Where a command of the menu comes from, shown next to it.
slash-source-app = 应用
slash-source-extension = 扩展
slash-source-prompt = 提示词
slash-source-skill = 技能
# What a command takes after its name: square brackets when it also runs
# without it.
slash-arguments-instructions = [说明]
slash-arguments-provider = [提供商]
slash-arguments-name = <名称>
slash-compact = 总结较早的历史，腾出上下文
slash-tree = 浏览会话树并跳到其他位置
slash-fork = 从你的某条消息分叉出新会话（会打开会话树）
slash-clone = 把这个会话复制为新会话
slash-model = 切换模型
slash-login = 让 pi 登录模型提供商
slash-logout = 让 pi 退出模型提供商
slash-new = 新建会话
slash-name = 重命名这个会话
slash-session = 显示会话信息、用量和费用
slash-copy = 复制最后一条回答
slash-export = 把会话导出为 HTML

## Chat: a question from pi or a plugin

# In the message field while a question waits for typed text.
dialog-answer-placeholder = 输入你的回答。按 Enter 发送，按 Esc 取消。
dialog-yes = 是
dialog-no = 否
dialog-answer-below = 请在下方的消息框中回答
dialog-empty-answer = （空回答）
dialog-cancelled = 已取消
dialog-closed = 已不再等待回答
# What the keys under a question do: "↑↓ choose", "Enter answer", "Esc cancel".
dialog-key-choose = 选择
dialog-key-answer = 回答
dialog-key-send = 发送
dialog-key-cancel = 取消
dialog-or-type = 也可以在下方输入编号或自己的回答
dialog-pi-is-asking = pi 正在提问
dialog-pi-asked = pi 提问过

## Chat: the full output of a command

log-lines = { $count } 行
log-loading = 正在加载完整日志…
log-file-gone = 完整日志已不存在（{ $error }）；这里是 pi 返回的内容。
log-showing-the-end = 显示最后 16 MB；日志文件中还有 { $megabytes } MB。
log-live = 实时：最新的输出（pi 最多发送 2000 行或 50 KB）。命令结束后，完整日志会在这里打开。
log-cut-and-gone = pi 截断了这段输出，而完整日志文件已不存在。
log-no-output-yet = 还没有输出…
log-no-output = 没有输出。
log-copy-the-log = 复制日志
log-call = 调用
log-output = 输出
log-copy-the-call = 复制调用内容
log-open-in-editor = 在编辑器中打开
log-close = 关闭

## Chat: links to other sessions in a tool call

# A short reason next to a link that cannot be opened, then the long one for
# its tooltip.
link-file-not-found = 找不到文件
link-file-not-found-long = { $file } 不存在。
link-unreadable = 无法读取
link-unreadable-long = 无法读取 { $file }：{ $error }。
link-not-a-session = 不是 pi 会话
link-not-a-session-long = { $file } 不是 pi 的会话文件。

## Plugins

plugin-show = 显示
plugin-hide = 隐藏
plugin-cancel = 取消
# What the keys under a plugin's question do: "Enter submit", "Esc cancel".
plugin-key-submit = 提交
plugin-key-next = 下一步
plugin-key-cancel = 取消
plugin-key-move = 移动
plugin-key-toggle = 切换
plugin-key-pick = 选择
# Under a field for a secret such as an API key.
plugin-secret-note = 只会交给插件，不会发给模型，也不会出现在聊天中
plugin-next = 下一步
plugin-back = 上一步
# On a view a plugin draws in a tool call, such as a game.
plugin-playing-elsewhere = 正在较新的消息中运行
plugin-release-keyboard = 按 Esc 释放键盘
plugin-click-to-play = 点按开始
plugin-starting = 正在启动 { $title }…
plugin-type-your-answer = 输入你的回答
plugin-other = 其他
plugin-already-loaded = 插件 { $id } 已加载；已跳过 { $folder } 中的副本。
plugin-not-loaded = 未加载的插件：{ $errors }
plugin-input = 输入
plugin-secret-placeholder = 粘贴或输入内容
plugin-submit = 提交
plugin-unavailable = 插件“{ $name }”不可用：{ $error }
plugin-no-messages = 插件“{ $name }”不接受消息：{ $error }
plugin-could-not-start = 无法启动插件“{ $name }”：{ $error }
plugin-stopped = 插件“{ $name }”因出错而停止。{ $details }

## Search in sessions

search-placeholder = 搜索会话…
search-match-case = 区分大小写
search-match-whole-words = 全词匹配
search-use-regular-expression = 使用正则表达式
search-invalid-regular-expression = 正则表达式无效：{ $error }
search-about = 搜索侧边栏中所有项目的会话里你写的内容和 pi 的回答。不搜索工具输出。
search-no-matches = 没有匹配项
# { $matches } and { $sessions } are numbers that pick the form; { $shown } is
# { $matches } written for reading: "1,204".
search-found = 在 { $sessions } 个会话中找到 { $shown } 处匹配
# { $found } is the text above.
search-found-truncated = { $found }。已在 { $limit } 处停止：请缩小搜索范围以查看其余结果
search-matches = { $shown } 处匹配
search-searching = 正在搜索
search-more-lines = 这个会话中还有其他匹配的行；打开它即可查看。
# The title of the search.
search-title = 搜索会话
search-close-search = 关闭搜索
search-regex-too-big = 正则表达式过大
search-untitled-session = 未命名会话

## Find in the session (⌘F): a bar over the messages

find-placeholder = 在此会话中查找…
find-no-matches = 无匹配
find-previous = 上一个匹配
find-next = 下一个匹配
find-close = 关闭

## The Changes panel

changes-modified = 已修改
changes-added = 已添加
changes-deleted = 已删除
changes-renamed = 已重命名
changes-untracked = 未跟踪
changes-renamed-from = 由 { $path } 重命名
# Above the list: "3 files  +12 −4".
changes-files = { $count } 个文件
changes-more-lines = 还有 { $count } 行未显示
changes-binary-file = 二进制文件
changes-no-text-changes = 没有文本更改
changes-no-session = 打开一个会话，即可查看其项目的更改。
changes-reading-git-diff = 正在读取 git diff…
changes-not-a-repository = 这个项目不是 git 仓库。
changes-git-diff-failed = git diff 失败：{ $error }
changes-none = 与 HEAD 相比没有更改。
changes-title = 工作区与 HEAD 的差异
changes-refresh = 刷新
changes-could-not-run-git = 无法运行 git：{ $error }
changes-git-exited-with = git 已退出：{ $status }
changes-review-add-comment = 在此行添加审查意见
changes-review-clear = 清空所有审查意见
changes-review-comment-placeholder = 输入要发送给智能体的审查意见…
changes-review-count = { $count } 条审查意见
changes-review-delete = 删除意见
changes-review-edit = 编辑意见
changes-review-save = 保存
changes-review-send = 发送给智能体

## The Files panel

files-reveal-in-finder = 在访达中显示
files-show-in-file-manager = 在文件管理器中显示
files-no-session = 打开一个会话，即可查看其项目的文件。
files-could-not-read = 无法读取文件夹：{ $error }
files-empty = 这个文件夹是空的。
files-refresh = 刷新
files-open-in-editor = 在编辑器中打开
files-add-to-message = 添加到消息
files-copy-relative-path = 复制相对路径

## The file viewer

file-loading = 正在加载…
file-empty = 这个文件是空的。
file-binary = 二进制文件，不在此显示。
file-too-large = 这个文件大于 { $megabytes } MB，太大而无法在此显示。
file-read-failed = 无法读取文件：{ $error }
file-image-failed = 无法显示图片：{ $error }
file-image-too-large = 这张图片太大，无法在此显示。
file-preview = 预览
file-source = 源码
file-wrap = 自动换行
file-wrap-hint-on = 长行会自动换行
file-wrap-hint-off = 长行可横向滚动
file-changes-count = ±{ $count }
file-changes-count-hint = 跳转到自 HEAD 起的下一处更改
file-find-placeholder = 在此文件中查找…
file-find-count = { $current } / { $total }
file-find-count-more = { $current } / { $total }+
# { $count } is a number that picks the form; { $shown } is { $count }
# written for reading: "1,204".
file-status-lines = { $shown } 行
file-status-chars = { $shown } 个字符
file-status-eol-mixed = 混合换行符
# The size of the file in the footer of a file tab. { $size } is the number
# in that unit: "512", "1.5".
file-status-bytes = { $size } B
file-status-kilobytes = { $size } KB
file-status-megabytes = { $size } MB
file-status-gigabytes = { $size } GB

## Settings

settings-no-such-theme = 主题文件夹中没有主题“{ $name }”；改为跟随系统外观。
settings-could-not-save = 无法保存：{ $error }
settings-not-an-object = 文件必须包含一个 JSON 对象
settings-theme-file-empty = "themes" 中没有主题
settings-theme-needs-background = 需要 "background" 颜色（或 "style": {"{"}"editor.background"{"}"}）
# A value typed into a setting of a plugin. { $setting } is its title.
settings-does-not-fit = “{ $text }”不符合“{ $setting }”的要求。
settings-theme-not-loaded = 主题未加载：{ $error }
settings-width-standard = 标准
settings-width-wide = 宽
settings-width-full = 全宽
settings-new-theme = 新建主题
settings-could-not-create-a-theme = 无法创建主题：{ $error }
settings-open-the-themes-folder = 打开主题文件夹
# The buttons around a text size.
settings-smaller = 缩小
settings-larger = 放大
settings-title = 设置
settings-about = 保存在 { $file }。一切以这个文件为准：可以手动编辑，也可以让智能体修改，保存后应用会立即生效。
settings-open-settings-json = 打开 settings.json
settings-file-unreadable = 无法读取 settings.json，继续使用之前的设置：{ $error }
settings-model-providers = 模型提供商
settings-language = 语言
settings-language-about = 界面语言。“跟随系统”会使用设备的语言。pi 和模型输出的内容不会被翻译。
# The first choice of the language: follow the system.
settings-language-system = 跟随系统
settings-your-languages = 自定义语言
settings-your-languages-about = { $folder } 中的 Fluent 文件。以新语言命名的文件（例如 de.ftl）会添加该语言；以上面某种语言命名的文件会修改它的文本。保存后立即生效。
settings-new-language = 新建语言
settings-could-not-create-a-language = 无法创建语言文件：{ $error }
settings-open-the-languages-folder = 打开语言文件夹
settings-appearance = 外观
settings-theme-palette = 主题配色
settings-theme-palette-about = 界面和代码的内置配色。
settings-theme-mode = 主题模式
settings-mode-system = 跟随系统
settings-mode-light = 浅色
settings-mode-dark = 深色
settings-theme-mode-about = “跟随系统”会使用设备的浅色或深色外观。
settings-your-themes = 自定义主题
settings-your-themes-about = { $folder } 中的 JSON 文件。六种颜色就够了；Zed 主题也能用。保存后立即生效。
settings-chat-width = 聊天宽度
settings-chat-width-about = 消息和消息框最宽 { $width } px。其他宽度可以在 settings.json 中设置。
settings-chat-width-full-about = 消息和消息框占满整个窗口宽度。
settings-scrollbar = 滚动条
settings-scrollbar-about = “跟随系统”会按设备设置显示：macOS 上按“显示滚动条”设置，Windows 和 Linux 上始终显示。
settings-scrollbar-system = 跟随系统
settings-scrollbar-always = 始终
settings-scrollbar-never = 从不
settings-file-tabs = 文件标签页
settings-file-tabs-about = 从文件面板打开的文件显示在哪里。
settings-file-tabs-tabs = 标签页
settings-file-tabs-pane = 侧边窗格
settings-status-bar = 状态栏
settings-status-bar-about = 窗口底部的状态栏，显示模型、上下文和套餐限额。
settings-status-bar-show = 显示
settings-status-bar-hide = 隐藏
settings-fonts = 字体
settings-interface-font = 界面字体
settings-interface-font-about = 整个界面使用的字体。".SystemUIFont" 表示系统字体。
settings-interface-size = 界面大小
settings-interface-size-about = 放大或缩小界面：文字、图标、行和按钮。消息和代码保持各自的字号。
settings-message-size = 消息字号
settings-message-size-about = 你的消息和智能体回答的文字大小。
settings-code-font = 代码字体
settings-code-font-about = 代码块、工具输出和行内代码使用的字体。
settings-code-size = 代码字号
settings-code-size-about = 消息中代码块和已打开文件的文字大小。
settings-updates = 更新
settings-auto-update = 应用更新
settings-auto-update-about = “自动”会在后台下载新版本，由你决定何时重启。“先询问”会提示有新版本，点按后才下载。“关闭”只在你使用“检查更新”时才查找，找到后也会先询问。
settings-auto-update-auto = 自动
settings-auto-update-ask = 先询问
settings-auto-update-off = 关闭

## Settings: logging pi in to a model provider

login-filter-placeholder = 查找提供商…
login-pi-is-not-ready-yet = pi 还没准备好。
login-your-answer = 你的回答
login-could-not-start-pi = 无法启动 pi：{ $error }
login-done = pi 现在可以使用 { $provider } 了。
login-done-reloaded = pi 现在可以使用 { $provider } 了。已重新加载打开的会话。
login-done-reload-later = pi 现在可以使用 { $provider } 了。等工作完成后请重新加载会话（⌘⇧R），它们才会用上。
login-could-not-answer-pi = 无法回复 pi：{ $error }
login-logged-out = 已退出 { $provider }。已打开的会话在重新加载（⌘⇧R）之前仍会使用它。
login-about = 用账号或 API 密钥让 pi 登录提供商，和在 pi 终端里使用 /login 一样。登录由 pi 完成，凭据保存在 { $file }；本应用从不读取。
login-asking-pi-about-providers = 正在向 pi 查询提供商
login-could-not-list-providers = 无法列出提供商：{ $error }
# How a provider that is ready got its credentials.
login-how-account = 账号
login-how-api-key = API 密钥
login-how-stored = 已保存的凭据
login-how-environment = 环境变量或 models.json
login-no-provider-yet = pi 还没有配置任何提供商。
login-ready = 可用
# Before the row of provider buttons.
login-log-in-to = 登录
login-more-providers = 还有 { $count } 个：输入即可查找
login-no-provider-matches = 没有匹配的提供商。这里列出的是 pi 能登录的提供商。
login-logging-in-to = 正在登录 { $provider }
login-logged-in-to = 已登录 { $provider }
login-cancelled = 已取消登录 { $provider }
login-did-not-finish = 登录 { $provider } 未完成
login-open-in-the-browser = 在浏览器中打开
login-log-out = 退出登录
login-send = 发送
login-use-an-api-key-instead = 改用 API 密钥
login-cancel = 取消
login-close = 关闭
login-could-not-run-pi = 无法运行 pi：{ $error }
login-no-provider-list = pi 没有列出提供商
login-logout-failed = pi auth logout 失败

## pi's version, and updates of pi and its extensions

piup-not-tested-chip = pi { $version } · 尚未测试
piup-not-tested-tooltip = 本应用测试过的 pi 最高为 { $major }.{ $minor }.x。应该可以正常使用；请检查应用更新。
piup-works = 可与这个版本的 Pi Code 配合使用。
piup-not-tested = 尚未与本应用一起测试（测试到 { $major }.{ $minor }.x）。应该可以正常使用；如果出问题，请检查应用更新。
piup-too-new = 本应用支持 pi { $major }.x。请先更新 Pi Code，或等待支持 pi { $latest } 的版本。
piup-title = pi 更新
piup-update-pi = 更新 pi
piup-updating-pi-to = 正在把 pi 更新到 { $latest }
piup-check-for-app-updates = 检查应用更新
piup-updating-package = 正在更新 { $package }
piup-update = 更新
piup-extension-updates = 扩展更新
# After an update. { $label } is one of the "Updating …" texts above.
piup-done = { $label }：完成。
piup-done-reloaded = { $label }：完成。已重新加载打开的会话。
# Some sessions were reloaded; these were not, because pi is working in them.
piup-done-reload = { $label }：完成。pi 正在工作的会话在重新加载（⌘⇧R）之前仍使用旧版本。
piup-failed = { $label }失败：{ $error }
# The button next to the pi version, and how its check ended.
piup-check = 检查 pi 和扩展的更新
piup-checking = 正在检查…
piup-up-to-date = pi 和扩展已是最新版本。
piup-check-failed = 无法检查更新：{ $error }
# In the title bar, when extensions have updates.
piup-extensions = { $count } 个扩展
piup-update-all = 全部更新（{ $count }）
piup-updating-extensions = 正在更新 { $count } 个扩展

appup-available = Pi Code { $version } 可以更新
appup-title = Pi Code 更新
appup-about = 更新会在后台下载。准备好后，标题栏中会出现“重启以更新”。
appup-download = 下载
appup-see-changes = 查看更新内容

## Running pi

pi-not-found = 找不到 pi。请安装 pi，或在 PI_EXECUTABLE 中设置它的路径。
pi-version-unreadable = 无法读取 { $program } 的版本：{ $details }
pi-too-old = 已安装的 pi { $version }（{ $program }）太旧：本应用需要 pi { $needed } 或更高版本。请更新 pi，然后重新打开应用。
pi-too-new = 已安装的 pi { $version }（{ $program }）是新的大版本：本应用支持 pi { $major }.x。请检查应用更新。
# A setup names a pi that is not there.
pi-no-such-file = 没有这个文件
pi-could-not-run-pi = 无法运行 pi：{ $error }
pi-update-failed = pi update 失败
pi-unexpected-output = 意外的输出 `{ $output }`
pi-exited-with = 已退出：{ $status }
pi-timed-out = 超时且无法停止：{ $error }
pi-no-answer = { $seconds } 秒内没有响应
pi-exited-before-rename = pi 在重命名会话之前就退出了
pi-rename-failed = 重命名失败
pi-process-stopped = 进程已停止
pi-process-no-input = 进程不接受输入

## Updating the app

update-not-in-dev-build = 更新只在已安装的应用中可用，开发版本不支持
update-download-gone = 已下载的更新不见了；将重新下载
update-could-not-restart = 无法重启以更新：{ $error }
update-app-not-found = 找不到要重新启动的应用：{ $error }
update-could-not-relaunch = 无法重新启动：{ $error }；请再次打开应用
update-unexpected-answer = GitHub 返回了意外的内容：{ $error }
update-could-not-run-curl = 无法运行 curl：{ $error }
update-rate-limited = GitHub 暂时限制了来自这个网络的更新检查。应用稍后会自动重试。
update-github-did-not-answer = GitHub 没有响应：{ $error }
update-no-home = 没有主目录
update-no-app-inside = 下载的文件中没有应用
update-wrong-app = 下载的不是 Pi Code { $version }（{ $identifier } { $found }）
update-cannot-write-move = 无法写入应用所在的 { $folder }（{ $error }）；请把应用移到有写入权限的文件夹
update-app-does-not-run = 下载的应用无法运行：{ $error }
update-wrong-version = 下载的不是 Pi Code { $version }（{ $found }）
update-cannot-write = 无法写入应用所在的 { $folder }（{ $error }）
update-could-not-replace = 无法替换应用：{ $error }
update-could-not-install = 无法安装更新：{ $error }
update-app-has-no-name = 应用没有名称
update-missing-key = 下载的应用中没有 { $key }
update-not-signed-by-developer = 更新不是由 Pi Code 的开发者签名的，因此没有安装，当前版本保持不变（{ $error }）
update-not-signed = Pi Code { $version } 没有签名，因此没有安装，当前版本保持不变。新版本在全部构建完成后才会获得签名。
update-signature-not-valid = Pi Code { $version } 的签名无效，因此没有安装，当前版本保持不变
update-signature-other-version = Pi Code { $version } 的签名属于版本 { $found }，因此没有安装，当前版本保持不变
update-signature-other-file = 更新的签名不包含 { $file }，因此没有安装，当前版本保持不变
update-download-changed = 下载的文件不是已签名的文件，因此没有安装，当前版本保持不变

## Deleting a session file

trash-failed = 无法把文件移到废纸篓
trash-failed-recycle-bin = 无法把文件移到回收站
trash-no-tool = 找不到回收站工具（请安装 gio、kioclient 或 trash-cli）

## Dates and durations

# { $month } is a number from 1 to 12.
month-short = { $month } 月
# When a message was sent: "12 Nov 14:05", "12 Nov 2025 14:05" and, in the
# tooltip, "12 Nov 2025, 14:05:09".
time-this-year = { month-short } { $day } 日 { $time }
time-other-year = { $year } 年 { month-short } { $day } 日 { $time }
time-full = { $year } 年 { month-short } { $day } 日 { $time }
# How long ago a session was used, next to it in the sidebar: "now", "5m",
# "2h", "3d". Keep it short.
age-now = 刚刚
age-minutes = { $count }分钟
age-hours = { $count }小时
age-days = { $count }天
# How long a tool ran: "850 ms", "4.2 s", "3 m 05 s".
duration-ms = { $ms } 毫秒
duration-s = { $seconds } 秒
duration-m-s = { $minutes } 分 { $seconds } 秒
# The time left until a limit resets or the prompt cache expires.
until-under-a-minute = 不到 1 分钟
until-minutes = { $minutes } 分钟
until-hours = { $hours } 小时 { $minutes } 分钟
until-days = { $days } 天 { $hours } 小时
# The limits of a subscription plan.
limit-weekly = 每周限额
limit-monthly = 每月限额
# In the bar at the bottom of the window; very little room.
status-limit-monthly = 月度
status-limit-weekly = 每周
status-limit-daily = 每日
status-limit-hours = { $hours } 小时
status-usage-context = 上下文 { $percent }%
# In place of the cost: the model runs on this computer.
status-usage-local = 本地
status-usage-tooltip = 点击查看详情
limit-daily = 每日限额
limit-hours = { $hours } 小时限额
limit-minutes = { $minutes } 分钟限额

## pi setups: a pi of its own for a project

setups-not-a-list = "pi_setups" 必须是配置列表。
setups-no-name = "pi_setups" 中的第 { $number } 个配置没有 "name"，已跳过。
setups-duplicate = 有两个名为“{ $name }”的配置；已跳过第二个。
setups-project-twice = { $project } 同时列在配置“{ $first }”和“{ $second }”中；它使用“{ $first }”。
# pi is working in these projects, so their sessions were not restarted.
setups-reload-to-apply = 这些项目的 pi 配置已更改：{ $projects }。请在 pi 完成后重新加载项目的会话（⌘⇧R），它们才会用上。
# The section of Settings.
setups-title = pi 配置
setups-about = 配置决定 pi 如何为其项目运行：使用哪个 pi，以及哪个代理文件夹（含各自的账号、设置和扩展）。不在任何配置中的项目使用默认的 pi。pi 的环境变量和参数在 settings.json 中设置。
# The pi found on the system, with its own agent folder.
setups-default = 默认
# The menu of a project in the sidebar.
setups-menu-title = 此项目运行于
setups-manage = 管理配置…
setups-new = 新建配置
# The name a new setup gets.
setups-new-name = 配置 { $number }
setups-remove = 删除配置
setups-field-name = 名称
setups-field-agent-dir = 代理文件夹
setups-field-pi = pi
# Shown in the empty pi field of a setup.
setups-field-pi-placeholder = 系统中找到的 pi
setups-projects = { $count } 个项目
# A setup also sets environment variables and arguments in settings.json.
setups-extras = 变量：{ $variables }，参数：{ $arguments }
# Above the list of model providers: whose accounts they are.
setups-providers-of = 账号所属配置

## Setups on other machines

# Section on the Settings page: machines that run pi for the app, reached with ssh.
remote-title = 其他机器
remote-about = pi 在另一台机器上运行，应用通过 ssh 连接。关闭应用或断开连接后，pi 会在那里继续工作。ssh 登录必须无需密码。首次连接时，应用会在那台机器的 ~/.pi-gpui 中放入一个小型辅助程序；删除该文件夹即可移除。
remote-new = 添加机器

# What comes after "ssh": a name from ~/.ssh/config or user@address.
remote-field-host = ssh 地址
remote-field-pi-placeholder = 在那台机器上找到的 pi
remote-connected = 已连接到 { $host }
remote-connecting = 正在连接 { $host }…
remote-installing = 正在设置 { $host }…
remote-retry = 重新连接
remote-reload = 重新加载这台机器上的 pi 和已打开的会话
remote-goes-on = pi 会继续在 { $host } 上工作。侧边栏中的绿点表示它在运行，也可以在那里停止它。
remote-add-project = 添加项目
remote-no-projects = 还没有项目
remote-folder-placeholder = 那台机器上的文件夹
# The dialog that chooses a folder there. $name is the name of the setup.
remote-folder-title = 在 { $name } 上添加项目
# In place of the version in the sidebar; very little room.
remote-no-pi = 没有 pi

# The panel of a machine, opened from its row in the sidebar.
machine-panel-open = 这台机器的状态、会话和更新
# Under a number: how many pi processes there do this.
machine-panel-working = 工作中
machine-panel-asking = 等待你回复
machine-panel-idle = 空闲
machine-panel-system = 系统
# Since when the machine is on; the value is one of the three times below.
machine-panel-uptime = 已运行
# Busy cores on average over the last minute.
machine-panel-load = 负载
machine-panel-load-of = { $load } / { $cores } 核
machine-panel-memory = 已用内存
machine-panel-disk-free = 磁盘可用
# An amount of memory or disk, like "8 GB of 16 GB".
machine-panel-of = { $part } / { $total }
machine-panel-days = { $days } 天 { $hours } 小时
machine-panel-hours = { $hours } 小时 { $minutes } 分钟
machine-panel-minutes = { $minutes } 分钟
machine-panel-check = 检查更新
machine-panel-reload = 重新加载 pi
machine-panel-old-helper = 这台机器上的辅助程序来自旧版应用。在没有任何工作进行时点击“重新加载 pi”，即可替换它。

remote-not-a-folder = 这不是文件夹。
remote-offline-title = 未连接到 { $host }
remote-chip-offline = { $host }：未连接
remote-try-in-a-terminal = 在终端中试试
remote-setups-not-a-list = "remote_setups" 必须是配置列表。
remote-setups-no-host = "remote_setups" 中的第 { $number } 个配置没有 ssh 可用的 "host"，已忽略。
remote-upload-failed = 无法将 { $file } 复制到 { $host }：{ $error }
remote-upload-folder = { $file } 是文件夹。另一台机器上的会话只能附加文件。
remote-upload-too-big = { $file } 太大，无法附加。最多可将 100 MB 的文件复制到另一台机器。

# Above the message field while the connection is lost.
remote-chat-offline = 连接已断开。pi 在 { $host } 上继续工作；正在重新连接…
remote-chat-sending = 正在发送
remote-chat-cut-off = 连接断开期间 pi 在完成之前停止了。告诉它继续即可。

# $reason is a sentence from below or ssh's own words.
machine-not-connected = 未连接到 { $host }：{ $reason }
machine-no-answer = { $host } 没有响应。
machine-lost = 与 { $host } 的连接已断开。
machine-no-login = { $host } 拒绝登录。ssh 必须能用密钥登录，无需密码。
machine-unknown-host-key = ssh 还不认识 { $host } 的密钥。请先在终端中用 ssh 连接一次并确认。
machine-no-ssh = 无法启动 ssh：{ $error }
machine-other-version = { $host } 上另一版本应用的辅助程序仍在工作。请更新两台电脑上的应用。
machine-unknown-system = { $host } 运行的是 { $system }。应用只能在 macOS 和 Linux（x86_64 和 arm64）上运行那里的 pi。
machine-program-missing = 此版本的应用缺少适用于 { $target } 的辅助程序。
machine-install-failed = 无法在 { $host } 上启动辅助程序。
machine-pi-gone = 连接断开期间 pi 停止了，例如因为机器重启。会话已保存；重新加载即可继续。

# After "pi stopped": why.
machine-pi-taken = 此会话已在另一个窗口或另一台电脑上打开。
machine-wrong-project = 此项目所在的机器已不在任何配置中。
pi-not-found-there = 在 { $host } 上找不到 pi。请在那里安装，或在设置中指定路径。


## Permissions, project trust, queues and background attention

perm-mode-plan = 规划模式（只读）
perm-mode-plan-short = 规划
perm-mode-plan-desc = 仅探索与制定方案，不修改文件或执行变更命令。
perm-mode-dont-ask = 静默拒绝
perm-mode-dont-ask-short = 严格
perm-mode-dont-ask-desc = 遇到需要审批的工具时直接拒绝，不弹窗询问。
perm-mode-default = 执行前询问
perm-mode-default-short = 询问
perm-mode-default-desc = 写入文件或运行命令前请求你的确认。
perm-mode-accept-edits = 自动允许编辑
perm-mode-accept-edits-short = 允许编辑
perm-mode-accept-edits-desc = 自动批准文件编辑；Shell 命令仍会询问。
perm-mode-auto = 自动模式
perm-mode-auto-short = 自动
perm-mode-auto-desc = 自动放行常规工具；高风险操作仍会询问。
perm-mode-bypass = 跳过全部审批
perm-mode-bypass-short = 放行
perm-mode-bypass-desc = 直接执行所有本地工具，不进行审批拦截。
perm-popover-title = 权限模式
perm-popover-subtitle = 按风险从只读到完全放行依次递增
perm-mode-tooltip = 权限模式：{ $mode }
perm-banner-queue = 第 { $current } / { $total } 项
perm-risk-high = 高风险
perm-risk-review = 需确认
perm-risk-low = 低风险
perm-subagent-badge = 子智能体
perm-destructive-alert = 高危命令片段：
perm-details-show = 详情
perm-details-hide = 收起详情
perm-allow-once = 允许一次
perm-allow-session = 本会话允许
perm-allow-always = 始终允许
perm-allow-always-rule = 始终允许（{ $rule }）
perm-reject = 拒绝
perm-reason-toggle = 填写原因…
perm-reason-placeholder = 可选：填写拒绝原因…
perm-send-denial = 发送拒绝

trust-banner-title = 此项目包含可改变 Pi 行为的本地配置
trust-banner-body = { $path } 包含项目级资源（配置、扩展、技能、提示词、主题或系统提示词）。在信任此项目之前，Pi 不会加载它们。
trust-and-remember = 信任并记住
trust-this-session = 仅本次会话信任
trust-dont-trust = 不信任
trust-parent-folder = 信任上级目录
trust-untrusted-notice = 项目资源未被信任，Pi 当前未加载它们。
trust-button = 信任…

chat-pause = 暂停
chat-pausing = 正在暂停…
chat-pause-tooltip = 当前步骤完成后优雅暂停（按 Esc 立即停止）
chat-pausing-force-stop-tooltip = 正在等待当前步骤结束——再次点击立即强制停止
chat-resume = 继续运行
chat-continue = 继续
chat-follow-up = 排队
chat-paused-title = 已暂停
chat-stopped-title = 尚未完成便已停止
chat-queue-header = 已排队 { $count } 条消息
chat-queue-steer-badge = 插队
chat-queue-followup-badge = 后续
chat-queue-clear = 清空队列
chat-plan-ready = 方案已就绪
chat-plan-keep-planning = 继续规划
chat-plan-execute-auto = 执行（自动）
chat-plan-execute-accept-edits = 执行（允许编辑）
chat-plan-execute-prompt = 请按上述方案开始执行。
chat-post-turn-files = 已更新 { $count } 个文件
chat-post-turn-review = 查看变更

titlebar-need-you = { $count } 个待处理
titlebar-need-you-tooltip = 跳转到下一个需要你处理的会话
titlebar-approval-waiting = { $count } 项待审批


## Pie transcript: thoughts, codemode and completed-turn folding

chat-thought-label = 思考
chat-thought-steps = { $count } 步
chat-codemode-label = 代码
chat-codemode-lines = { $count } 行
chat-group-worked = 执行了 { $count } 步
chat-group-scripts = 运行了 { $count } 个脚本
chat-group-tools = { $count } 次工具调用
chat-group-failed = { $count } 项失败
chat-turn-worked-for = 用时 { $duration }
chat-turn-thought-for = 思考了 { $duration }
chat-turn-worked-fallback = 思考与执行
narrator-dur-s = { $secs }秒
narrator-dur-m = { $mins }分钟
narrator-dur-ms = { $mins }分钟 { $secs }秒
narrator-dur-h = { $hours }小时
narrator-dur-hm = { $hours }小时 { $mins }分钟
narrator-thinking = 思考中…
narrator-working = 处理中…
narrator-completed = 已完成 { $count } 步
narrator-more = +{ $count } 项
narrator-live-reading = 正在读取 { $target }
narrator-live-reading-file = 正在读取文件…
narrator-live-creating = 正在创建 { $target }
narrator-live-creating-file = 正在创建文件…
narrator-live-editing = 正在编辑 { $target }
narrator-live-editing-file = 正在编辑文件…
narrator-live-running = 正在运行 { $target }
narrator-live-running-cmd = 正在运行命令…
narrator-live-searching = 正在搜索 "{ $target }"
narrator-live-searching-code = 正在搜索代码…
narrator-live-finding = 正在查找 { $target }
narrator-live-finding-files = 正在查找文件…
narrator-live-script = 正在运行脚本 · { $target }
narrator-live-script-generic = 正在运行脚本…
narrator-edited-one = 编辑了 { $first }
narrator-edited-two = 编辑了 { $first }、{ $second }
narrator-edited-many = 编辑了 { $first } 及另外 { $rest } 个文件
narrator-read-one = 读取了 { $first }
narrator-read-two = 读取了 { $first }、{ $second }
narrator-read-many = 读取了 { $first } 及另外 { $rest } 个文件
narrator-ran-one = 运行了 { $first }
narrator-ran-many = 运行了 { $first } 及另外 { $rest } 条命令
narrator-searched-one = 搜索了 "{ $first }"
narrator-searched-many = 搜索了 "{ $first }" 及另外 { $rest } 次
narrator-facet-edit = 编辑了 { $count } 个文件
narrator-facet-read = 读取了 { $count } 个文件
narrator-facet-command = 运行了 { $count } 条命令
narrator-facet-search = 搜索了 { $count } 次
narrator-facet-script = 运行了 { $count } 个脚本
narrator-facet-tool = { $count } 次工具调用


## Phase 3: Diff review comments, git worktrees and integrated terminal

changes-comment-placeholder = 输入评审意见…
changes-comment-save = 添加
changes-comment-cancel = 取消
changes-comment-line-tooltip = 点击此行添加评审意见
changes-send-comments = 发送 { $count } 条评论到对话
changes-clear-comments = 清空
changes-review-prompt-header = 请根据以下针对当前改动的评审意见进行修改：

worktree-create-tooltip = Git Worktree 管理
worktree-title = Git Worktree 隔离工作区
worktree-branch-placeholder = 新分支名（例如 feat/my-task）…
worktree-create-button = 创建
worktree-cancel-button = 取消
worktree-open-button = 打开
worktree-remove-button = 移除
worktree-main-badge = 主目录
worktree-created = 已打开 Worktree：{ $branch }
worktree-removed = 已移除 Worktree
worktree-none = 暂无其他 Worktree

panel-terminal = 终端
menu-terminal = 终端
terminal-no-workspace = 打开一个项目会话即可启动终端
terminal-clear = 清屏
terminal-restart = 重启终端
terminal-exited = 终端已退出（{ $code }）
terminal-failed = 无法启动终端：{ $error }


## Phase 1 Upgrade: Landing hero, context strip, unified tray and jump-to-latest

chat-landing-headline = 在 { $project } 中要做些什么？
chat-jump-to-latest = 回到底部
chat-recovery-title = 运行已中断
chat-recovery-default-summary = 上一次运行尚未完成即中断。
chat-recovery-unresolved-tools = 上一次运行有 { $count } 个未完成的工具调用
chat-recovery-discard = 丢弃

tray-show-secondary = 展开
tray-collapse-queued = 收起队列项
tray-collapsed-annotations = { $count } 条批注
tray-collapsed-queued = { $count } 条排队中
tray-collapsed-post-turn = 文件已更新

context-local-label = 本地
context-worktree-label = Worktree
context-local-tooltip = 直接在当前仓库中运行。点击切换为发送首条消息时自动创建隔离 Git Worktree。
context-worktree-armed-tooltip = 已武装：发送首条消息时将自动创建隔离 Git Worktree。点击切回本地模式。
context-open-project = 打开项目文件夹…
context-branches-header = 分支
context-branch-tooltip = 当前 Git 分支：{ $branch }
context-branch-dirty-tooltip = 当前 Git 分支：{ $branch }（{ $count } 项未提交）
context-branch-dirty-count = { $count } 项改动
context-new-worktree-chat = 新建 Worktree 会话…
context-branch-switch-failed = 无法切换到分支 { $branch }：{ $error }
context-worktree-promote-failed = 无法创建 Worktree：{ $error }
context-worktree-promoting = 正在创建隔离 Worktree…

## Phase 2 Upgrade: Context chips, GitHub # refs, paste folding, slash groups and permission UX

ctx-kind-quote = 引用
ctx-kind-annotations = 批注
ctx-kind-github = GitHub
ctx-kind-sidecar-linked = 关联主会话
ctx-kind-sidecar-conclusion = 伴随结论
ctx-remove = 移除
ctx-copy = 复制
ctx-expand-into-editor = 展开到输入框

gh-ref-loading = 正在加载 GitHub PR 与 Issue…
gh-ref-group-prs = Pull Requests
gh-ref-group-issues = Issues

paste-snippet-chip = 已粘贴文本 · { $count } 行
paste-snippet-expand-hint = 点击展开全文（共 { $count } 行）

slash-group-commands = 命令
slash-group-prompts = 提示词模板
slash-group-skills = 技能

perm-rules-none = 暂未配置自定义权限规则
perm-rules-count = 已启用 { $count } 条自定义权限规则
perm-project-access = 项目访问权限
perm-project-access-explain = 控制是否加载此仓库 .pi/ 目录下的项目级配置、技能与扩展。
perm-access-full = 完全信任
perm-access-asked = 待确认信任
perm-access-untrusted = 受限模式
perm-diff-more-lines = 其余 { $count } 行

composer-attach-tooltip = 添加文件或图片附件
composer-attach-prompt = 选择要附加的文件
model-provider-all = 全部

## Phase 3 Upgrade: Thinking modes, Codemode details, user bubbles, checkpoints, minimap & lightbox

settings-thinking-display = 思考过程显示
settings-thinking-display-about = 控制模型推理块的呈现方式：完全隐藏、折叠摘要或默认展开。
settings-thinking-hidden = 隐藏
settings-thinking-summary = 摘要
settings-thinking-expanded = 展开

user-edit-tooltip = 原地编辑并重发
user-edit-cancel = 取消
user-edit-send = 发送
user-resend-tooltip = 重新发送此消息
user-msg-show-full = 展开全文
user-msg-show-less = 收起

tool-diff-badge-tooltip = 点击在右侧 Diff 面板查看变更
codemode-calls-badge = { $count } 次子调用
codemode-show-all = 展开全部 { $count } 次调用
codemode-show-fewer = 收起部分调用
codemode-drawer-script = 脚本源码
codemode-drawer-output = 输出与控制台
codemode-drawer-error = 脚本错误

turn-modified-files = 本轮修改了 { $count } 个文件
turn-files-review = 审阅变更

checkpoint-restore-tooltip = 恢复工作区文件到此轮提问前的状态
checkpoint-restore-title = 恢复文件到此检查点？
checkpoint-restore-body = 此操作将把工作区文件还原到本轮发送前自动拍摄的快照，不会修改 Git HEAD 或提交历史。
checkpoint-computing-diff = 正在对比受影响的文件…
checkpoint-no-changes = 当前工作区与该检查点完全一致。
checkpoint-cancel = 取消
checkpoint-confirm = 恢复文件
checkpoint-restored = 已从检查点恢复 { $count } 个文件。
checkpoint-restore-failed = 无法恢复检查点：{ $error }

lightbox-image = 图片预览
lightbox-open-external = 外部打开
lightbox-click-to-zoom = 点击放大查看图片

## Phase 4 Upgrade: Rich Markdown alerts, code header copy feedback & universal annotations

md-alert-note = 说明
md-alert-tip = 提示
md-alert-important = 重要
md-alert-warning = 警告
md-alert-caution = 注意
md-code-label = 代码
md-copied = 已复制

annot-source-transcript = 对话内容
annot-source-diff = 变更 Diff
annot-source-terminal = 终端输出
annot-action-annotate = 批注
annot-action-sidecar = 问伴随助手
annot-action-quote = 引用
annot-modal-title = 添加批注
annot-note-placeholder = 输入你对这段内容的批注或追问…
annot-send-main = 填入主输入框
annot-add-to-pool = 加入批注池
annot-pool-chip-label = { $count } 条批注
annot-tray-header = { $count } 条待发送批注
annot-tray-insert = 注入输入框
terminal-annotate-tooltip = 批注最近的终端输出

## Phase 5 Upgrade: Sidecar companion chat thread

panel-sidecar = 伴随对话
menu-sidecar = 伴随对话
sidecar-linked = 关联主对话
sidecar-standalone = 独立模式
sidecar-linked-tooltip = 自动携带主会话最新上下文，方便随时针对当前进展追问。
sidecar-standalone-tooltip = 独立伴随线程，不携带主会话上下文。
sidecar-send-conclusion = 回传主对话
sidecar-send-conclusion-tooltip = 将伴随对话的最新结论作为上下文胶囊送回主输入框。
sidecar-new-thread = 新建伴随对话
sidecar-empty-hint = 在此随时追问细节或查源码，不会打断主对话流程。
sidecar-no-workspace = 打开一个项目会话即可启用伴随对话。

## Tabs & Right Inspector Workbench Upgrade

inspector-title = 右侧工作台
inspector-new-tab = 新建标签页
inspector-tab-actions = 标签页操作
inspector-close-tab = 关闭标签页
inspector-close-others = 关闭其他标签页
inspector-close-right = 关闭右侧标签页
inspector-close-all = 关闭全部标签页
inspector-empty-title = 尚未打开标签页
inspector-empty-about = 点击上方 + 或下方快捷按钮，打开文件、变更、终端、伴随对话或会话信息。
inspector-open-in-finder = 在访达中显示
inspector-copy-relative-path = 复制相对路径
inspector-copy-file-list = 复制修改文件列表
inspector-tab-session-info = 会话信息
inspector-tab-review = 变更审阅
inspector-turn-review-scope = 本轮变更
inspector-turn-review-show-all = 查看全部变更
inspector-turn-review-empty = 本轮修改的文件当前没有未提交的变更。
inspector-file-diff-scope = 单文件 Diff
inspector-file-diff-empty = 该文件当前没有未提交的变更。

titlebar-history-back = 后退
titlebar-history-forward = 前进
titlebar-back-to-session = 返回会话

session-info-overview = 概览
session-info-commands = 命令与技能
session-info-runtime = 运行态
session-info-no-session = 打开一个项目会话即可查看其运行态信息。
session-info-model = 模型
session-info-thinking = 思考深度
session-info-permission = 权限模式
session-info-workspace = 工作区
session-info-session-file = 会话文件
session-info-ephemeral = 尚未保存的会话
session-info-context = 上下文窗口
session-info-tokens = Token 消耗
session-info-tokens-in = 输入
session-info-tokens-out = 输出
session-info-tokens-cache-read = 缓存读取
session-info-tokens-cache-write = 缓存写入
session-info-cost = 预估费用
session-info-activity = 对话活动
session-info-turns = 对话轮次
session-info-messages = 消息数
session-info-tool-calls = 工具调用
session-info-budget = 上下文占比拆解
session-info-capabilities = 运行时能力
session-info-cap-supported = 已支持
session-info-cap-unavailable = 不可用
session-info-commands-empty = 当前尚未加载斜杠命令或技能。
session-info-open-full = 查看会话信息 →

## 主题预设

settings-preset-pie-sub = 纯净白与石墨灰
settings-preset-pure-black-sub = 高对比 OLED 纯黑
settings-preset-vesper-sub = 黑曜石与暖琥珀
settings-preset-forge-sub = 暖陶浅色 · 锻铜深色
settings-preset-rust-sub = 羊皮纸浅色 · 铸铁深色
settings-preset-ink-sub = 宣纸浅色 · 青瓷墨色
settings-preset-geist-sub = 极简单色与冰蓝
settings-preset-ayu-sub = 深海蓝与琥珀金
settings-preset-tokyo-night-sub = 钴蓝、薰衣草与青色
settings-preset-catppuccin-sub = 拿铁与摩卡柔和粉彩
settings-preset-emerald-sub = 森林翡翠与石板灰

## 系统通知

notif-turn-complete = 本轮对话已完成
notif-permission-needed = { $tool } 等待你的权限审批

## 设置中心外壳与导航

settings-group-personal = 个人偏好
settings-group-extensions = 扩展生态
settings-group-integrations = 集成与环境
settings-group-coding = 编程与会话

settings-tab-general = 通用
settings-tab-general-sub = 语言、系统通知、外部编辑器与工作区偏好
settings-tab-appearance = 外观与主题
settings-tab-appearance-sub = 主题预设、排版缩放、对话密度与动效
settings-tab-composer = 输入与默认项
settings-tab-composer-sub = 发送快捷键、回合后操作条与默认模型/思考深度
settings-tab-shortcuts = 快捷键
settings-tab-shortcuts-sub = 对话、工作台与已安装插件的快捷键速查
settings-tab-features = 特性开关
settings-tab-features-sub = pi-rs 一等运行时特性能力门控
settings-tab-mcp = MCP 服务
settings-tab-mcp-sub = MCP 工具服务器管理、工具列表与 OAuth 认证
settings-tab-skills = 技能目录
settings-tab-skills-sub = 全局与项目级斜杠技能浏览、预览与管理
settings-tab-plugins = 插件与扩展包
settings-tab-plugins-sub = 应用 UI 插件、Pi 原生插件与 JS 扩展包
settings-tab-pi-setups = Pi 与多环境
settings-tab-pi-setups-sub = 本地与远程 SSH Pi 环境、更新、信任与 RPC 诊断
settings-tab-providers = 模型供应商
settings-tab-providers-sub = 供应商账号登录、API 密钥与 OAuth 认证
settings-tab-usage-budget = 用量与预算
settings-tab-usage-budget-sub = Token 消耗统计、每日趋势与预算门控
settings-tab-projects = 项目洞察
settings-tab-projects-sub = 单仓与多仓启动上下文及指令文件开销分析
settings-tab-git = Git 与工作树
settings-tab-git-sub = Worktree、回合检查点、Diff 视图与仓库身份
settings-tab-permissions = 权限与规则
settings-tab-permissions-sub = 权限模式与 Deny / Ask / Allow 工具规则
settings-tab-sessions = 会话与存储
settings-tab-sessions-sub = 队列策略、自动压缩、自动重试与会话存储

settings-search-placeholder = 搜索设置…
settings-search-no-results = 没有找到匹配的设置项。
settings-setup-default = 默认环境
settings-window-maximize = 最大化
settings-window-restore = 还原
settings-reload-sessions = 重新加载会话
settings-copy-path = 复制路径
settings-open-in-editor = 在编辑器中打开
settings-close-preview = 关闭预览
settings-remote-local-only-banner = 当前项目位于远程 SSH 主机“{ $host }”。本页仅编辑本地环境配置；远程主机请在“Pi 与多环境”中管理。

settings-search-language = 界面语言
settings-search-language-desc = 切换界面语言或创建自定义 .ftl 语言文件
settings-search-notifications = 系统通知
settings-search-notifications-desc = 回合完成或等待权限审批时发送桌面通知
settings-search-editor = 外部编辑器
settings-search-editor-desc = 选择“在编辑器中打开”所使用的外部应用
settings-search-sidecar = 批注与伴随对话
settings-search-sidecar-desc = 划词悬浮操作胶囊与伴随对话主上下文关联
settings-search-updates = 工作区与更新
settings-search-updates-desc = 文件标签页位置与应用自动更新策略
settings-search-theme = 主题与预设
settings-search-theme-desc = 浅色/深色模式与 11 套双轨主题预设
settings-search-color-studio = 双轨调色工作室与 .pie-theme.json
settings-search-color-studio-desc = 独立定制 26 项语义色 Token、实时工作区预览、WCAG 2.1 对比度检查与主题导入导出
settings-search-fonts = 排版与缩放
settings-search-fonts-desc = 界面缩放、字体家族、缩进宽度与滚动条
settings-search-transcript = 对话展示
settings-search-transcript-desc = 思考过程展示、消息密度、回合元数据与减弱动效
settings-search-send-key = 发送快捷键
settings-search-send-key-desc = 切换 Return 或 ⌘/Ctrl+Return 发送消息
settings-search-post-turn = 回合后操作条
settings-search-post-turn-desc = 控制回合结束后显示的变更审阅与终端按钮
settings-search-agent-defaults = 默认模型与思考深度
settings-search-agent-defaults-desc = 新会话默认使用的供应商、模型与思考深度
settings-search-shortcuts = 快捷键速查
settings-search-shortcuts-desc = 检索、自定义内置快捷键并实时检测快捷键冲突
settings-search-features = 运行时特性开关
settings-search-features-desc = 管理 hashline、memory、subagents、schedule 等特性
settings-search-mcp = MCP 服务器
settings-search-mcp-desc = 配置 stdio 与 Streamable HTTP MCP 工具服务
settings-search-skills = 技能目录
settings-search-skills-desc = 浏览、预览与管理斜杠命令技能
settings-search-plugins = 插件与扩展包
settings-search-plugins-desc = 配置应用插件表单与 Pi 扩展包
settings-search-setups = 本地 Pi 环境
settings-search-setups-desc = 可执行路径、agent_dir、版本检测与扩展升级
settings-search-ssh = 远程 SSH 环境
settings-search-ssh-desc = 管理 SSH 主机与远程 Pi 实例
settings-search-trust = 受信任项目
settings-search-trust-desc = 查看与撤销已信任的项目工作区
settings-search-rpc = 诊断与配置文件
settings-search-rpc-desc = 配置文件就地预览与实时 JSON-RPC 负载录制
settings-search-providers = 供应商账号认证
settings-search-providers-desc = 通过 pi auth 登录、配置 API 密钥或登出
settings-search-usage = 用量与预算
settings-search-usage-desc = Token 消耗趋势与预算阈值管理
settings-search-projects = 项目启动上下文
settings-search-projects-desc = 分析 AGENTS.md、技能与启动指令上下文占用
settings-search-worktree = Git Worktree
settings-search-worktree-desc = 新建对话默认隔离模式与子模块自动检出
settings-search-checkpoint = 回合检查点
settings-search-checkpoint-desc = 隐藏 Git Ref 快照与未跟踪文件大小上限
settings-search-diff = Diff 视图与 Git CLI
settings-search-diff-desc = 空白字符、原始区块头、换行、体积上限与 Git 路径
settings-search-perm-mode = 权限模式
settings-search-perm-mode-desc = 全局默认权限模式与当前活跃会话实时切换
settings-search-perm-rules = 声明式工具规则
settings-search-perm-rules-desc = 编辑 Deny / Ask / Allow 工具权限规则列表
settings-search-queue = 消息队列模式
settings-search-queue-desc = 插话（Steering）与追问（Follow-up）队列派发策略
settings-search-compaction = 压缩、重试与存储
settings-search-compaction-desc = 自动压缩阈值、失败重试参数与删除会话确认


## 个人设置页与主题快切浮层

settings-enabled = 开启
settings-disabled = 关闭
settings-reload-after-change = 已写入 Pi 配置，重新加载会话即可立即生效。
settings-preview-json = 预览 JSON
settings-language-files = 自定义语言文件
settings-language-files-about = 创建或打开用户自定义 .ftl 翻译文件目录。
settings-notifications-title = 回合完成与权限审批通知
settings-notifications-about = 当对话完成或等待工具权限审批时发送系统桌面通知。
settings-system-notifications = 打开系统通知设置
settings-editor-auto = 自动（Zed / 系统默认）
settings-editor-detected = 已检测到的编辑器
settings-editor-detected-about = 选择从 Pi Code 打开文件时使用的外部编辑器。
settings-editor-custom = 自定义编辑器路径
settings-editor-custom-about = 可填可执行文件或 .app 路径（按回车或失焦保存）。
settings-editor-custom-placeholder = /Applications/Cursor.app 或 code
settings-selection-pill = 划词悬浮操作胶囊
settings-selection-pill-about = 在对话中选中文本后显示“批注 / 问伴随对话 / 引用 / 复制”浮层。
settings-sidecar-linked = 新建伴随对话默认关联主会话
settings-sidecar-linked-about = 自动将主对话最近一轮摘要附带到新开的伴随对话中。

settings-theme-gallery-about = 选择内置双轨配色主题，每套均包含精心调校的浅色与深色变体。
settings-ui-scale = 界面缩放
settings-ui-scale-about = 独立缩放窗口界面元素、按钮与标签，不影响正文与代码字号。
settings-agent-font-size = 对话正文字号
settings-agent-font-size-about = 调整用户消息与助手 Markdown 回答的文字大小。
settings-buffer-font-size = 代码字号
settings-buffer-font-size-about = 调整代码块、Diff 与文件查看器的文字大小。
settings-ui-font = 界面字体
settings-ui-font-about = 界面菜单与控件字体（默认使用 ".SystemUIFont"）。
settings-buffer-font = 等宽代码字体
settings-buffer-font-about = 代码块与差异视图使用的等宽字体家族。
settings-content-width = 对话栏最大宽度
settings-content-width-about = 限制对话消息流与输入框的最大水平宽度。
settings-tab-width = 制表符缩进宽度
settings-tab-width-about = 预览与差异视图中展开 Tab 时使用的空格数。
settings-transcript-density = 对话排版密度
settings-transcript-density-about = 调整消息行之间的纵向留白间距。
settings-density-comfortable = 舒适
settings-density-compact = 紧凑
settings-turn-metadata = 显示回合元数据
settings-turn-metadata-about = 在助手回答下方显示吞吐速率（tok/s）与改文件摘要。
settings-reduced-motion = 减弱动效
settings-reduced-motion-about = 减少非必要的界面过渡动画。

settings-send-key-title = 发送消息快捷键
settings-send-key-about = 选择直接按回车发送，还是按修饰键加回车发送。
settings-send-key-return = 回车发送
settings-send-key-mod-return = ⌘↩ 发送
settings-post-turn-enabled = 显示回合后操作条
settings-post-turn-enabled-about = 回合修改文件后在输入框上方展示快捷操作按钮。
settings-post-turn-review-about = 显示一键打开本轮变更审阅 Diff 面板的按钮。
settings-post-turn-terminal-about = 显示一键打开工作区终端的按钮（仅本地项目）。
settings-pi-default-clear = Pi 默认（清空覆写）
settings-default-thinking = 默认思考深度
settings-default-thinking-about = 写入当前所选环境 settings.json 的 defaultThinkingLevel。
settings-default-model = 默认模型
settings-default-model-about = 写入新会话默认的 defaultProvider 与 defaultModel。
settings-default-model-offline-about = 打开任意会话即可加载完整模型列表，离线时也可随时重置为 Pi 默认。
settings-agent-settings-file = Agent 配置文件
settings-dictation-title = 语音听写（应用插件）
settings-dictation-none = 尚未安装听写插件
settings-dictation-about = 语音输入能力由“插件与扩展包”中的可选应用插件提供。

settings-shortcuts-filter-placeholder = 按名称、分类或按键过滤快捷键…
settings-shortcuts-syntax-hint = 支持以 GPUI 语法（如 cmd-shift-k、alt-enter、ctrl-alt-c）或符号（⌘⇧K）自定义任意内置快捷键，保存后立即生效。
settings-shortcuts-edit-placeholder = cmd-shift-k
settings-shortcuts-custom-badge = 已自定义
settings-shortcuts-default-hint = 默认：{ $default }
settings-shortcuts-conflict-with = 冲突项：{ $others }
settings-shortcuts-conflicts-count = { $count } 处冲突
settings-shortcuts-reset = 恢复默认
settings-shortcuts-reset-all = 全部恢复默认
settings-shortcuts-saved-notice = 快捷键已保存并立即生效。
settings-shortcuts-reset-notice = 已恢复该快捷键默认绑定。
settings-shortcuts-reset-all-notice = 已将所有自定义快捷键恢复为默认值。
settings-shortcuts-plugin-readonly = 由插件清单管理
settings-shortcuts-err-empty = 请输入快捷键组合。
settings-shortcuts-err-modifier-only = 请包含主按键（例如 cmd-k）。
settings-shortcuts-err-bare-key = 字符按键需要搭配修饰键（cmd-、ctrl- 或 alt-），避免拦截正常输入。
settings-shortcuts-err-invalid = 快捷键语法无效（示例：cmd-shift-k）。
shortcuts-cat-general = 通用
shortcuts-cat-chat = 对话
shortcuts-cat-inspector = 工作台与导航
shortcuts-cat-plugins = 应用插件
shortcuts-permission-mode = 切换权限模式
shortcuts-pause-run = 暂停运行中的回合
shortcuts-force-abort = 强制中止运行
shortcuts-approve-once = 批准本次工具调用
shortcuts-approve-session = 本会话始终批准该工具
shortcuts-reject-permission = 拒绝工具调用

settings-more-appearance = 更多外观设置…
sidebar-theme-tooltip = 快速切换主题

## Pi 与多环境页

settings-setup-name-empty = 环境名称不能为空。
settings-setup-name-placeholder = 环境名称
settings-setup-exec-placeholder = 可选 pi 可执行文件路径
settings-setup-dir-placeholder = 可选 agent_dir 目录路径
settings-setup-projects-count = { $count } 个项目
settings-local-setups-about = 本地 Pi 可执行文件与配置目录。行内编辑路径后按回车或失焦自动保存。
settings-checking = 检查中…
settings-update-pi-to = 更新至 v{ $version }
settings-update-extensions = 更新扩展包
settings-update-extensions-count = 更新 { $count } 个扩展包
settings-update-log-ok = 上次更新成功
settings-update-log-failed = 上次更新失败
settings-view-update-log = 查看更新日志
settings-hide-log = 收起日志
settings-add-setup = 添加环境
settings-remove = 移除
settings-trust-about = 当前环境 trust.json 中保存的项目信任决策。
settings-trust-empty = 当前环境尚未保存任何项目信任决策。
settings-trusted = 已信任
settings-untrusted = 不信任
settings-trust-action = 信任
settings-untrust-action = 取消信任
settings-forget-trust = 忘记记录
settings-diagnostics-about = 预览本地 Pi 配置文件并按需录制实时 JSON-RPC 通信负载。
settings-reveal-only = 仅在访达中显示
settings-rpc-recording = 录制 JSON-RPC 负载
settings-rpc-recording-about = 在内存中保留最近 200 条收发 RPC 消息用于排查问题。
settings-view-payload-log = 查看负载日志
settings-clear = 清空
settings-rpc-log-empty = 尚未录制到 RPC 负载。请开启录制后在会话中发送一条消息。
settings-reconnect = 重新连接
settings-remote-invalid-host = 请输入有效的 SSH 主机地址（如 me@example.com 或 ~/.ssh/config 别名）。













## 供应商与插件页

settings-providers-setup-about = 在本地环境与 SSH 远程环境之间切换，管理对应环境的 pi auth 凭据。
settings-providers-reveal-auth = 显示 auth.json
settings-providers-refresh = 刷新
settings-providers-cli-note = 所有凭据操作均通过 pi auth CLI 执行，客户端绝不直接读写 auth.json。
settings-providers-invalid-title = 需要修复的凭据
settings-providers-invalid-hint = pi auth check 报告凭据无效，可通过 CLI 登出后重新登录或手动检查 auth.json。
settings-providers-repair = 修复（登出并重登）
settings-providers-custom-title = 自定义供应商与 models.json
settings-providers-custom-about = 面向 models.json 的自定义模型端点、Base URL 与请求头编辑器计划在 P1 阶段提供。
settings-providers-reveal-models = 显示 models.json

settings-plugins-track-app = 应用插件
settings-plugins-track-native = Pi 原生扩展
settings-plugins-track-js = Pi JS 扩展包
settings-plugins-app-about = 基于 stdio 协议的本地应用插件，可扩展命令、工具视图与插件设置项。
settings-plugins-folder-title = 插件目录
settings-plugins-folder-about = 将包含 plugin.json 的插件目录放入 { $folder }。
settings-plugins-open-folder = 打开插件目录
settings-plugins-reload = 重新加载插件
settings-plugins-reloaded = 已重新扫描插件清单。
settings-plugins-empty = 尚未安装任何应用插件。
settings-plugins-running = 运行中
settings-plugins-on-demand = 按需启动
settings-plugins-counts = { $commands } 个命令 · { $settings } 项设置
settings-plugins-native-p1-summary = Pi 原生扩展管理（清单发现、启停、加载诊断）计划在 P1 阶段提供；当前可先在“Pi 与多环境”中执行扩展更新。
settings-plugins-jump-setups = 前往 Pi 与多环境
settings-plugins-js-p1-summary = Pi JS / npm 扩展包管理（settings.json packages 与 pi install/remove/update）计划在 P1 阶段提供。

## 编码工作流页（Git、权限、会话）

settings-git-worktree-section = 工作树与分支
settings-git-worktree-section-about = 控制新建编码会话在 Git 工作树中的隔离行为。
settings-git-default-mode = 默认工作区模式
settings-git-default-mode-about = 选择直接在本地工作区开启新会话，或自动创建隔离的 Git 工作树。
settings-git-mode-local = 本地工作区
settings-git-mode-worktree = 隔离工作树
settings-git-submodules = 工作树自动检出子模块
settings-git-submodules-about = 创建新工作树时自动初始化并更新 Git 子模块。
settings-git-checkpoint-section = 回合检查点
settings-git-checkpoint-section-about = 在每轮助手修改前自动拍摄工作区快照，支持安全回滚。
settings-git-checkpoint-enabled = 启用回合检查点
settings-git-checkpoint-enabled-about = 在助手执行文件修改前自动创建检查点快照。
settings-git-checkpoint-max-mb = 未追踪文件体积上限
settings-git-checkpoint-max-mb-about = 创建检查点时跳过超过此大小的未追踪文件，防止仓库膨胀。
settings-git-diff-section = 差异视图
settings-git-diff-section-about = 配置审阅面板中 Diff 的计算方式与排版表现。
settings-git-diff-ignore-ws = 忽略空白字符变更（-w）
settings-git-diff-ignore-ws-about = 隐藏仅由缩进或空格引起的差异行。
settings-git-diff-raw-headers = 显示原始 Diff 块头
settings-git-diff-raw-headers-about = 在代码块上方展示标准 unified diff 块头（@@ -a,b +c,d @@）。
settings-git-diff-wrap = 长行自动折行
settings-git-diff-wrap-about = 在差异视图中软折行显示超长代码行，避免横向滚动。
settings-git-diff-max-kb = 最大 Diff 展示体积
settings-git-diff-max-kb-about = 超出此阈值的巨型 Diff 将自动截断以保证界面流畅。
settings-git-cli-section = Git 与 GitHub CLI 环境
settings-git-cli-section-about = 检测本地 Git 可执行文件与 GitHub CLI（gh）登录状态。
settings-git-executable = Git 可执行文件路径
settings-git-verify = 检测
settings-git-cli-missing = 无法执行 { $path }。
settings-git-gh-cli = GitHub CLI（gh）
settings-git-gh-missing = PATH 中未找到 gh 命令。
settings-git-gh-ready = 已登录
settings-git-gh-not-auth = 未登录
settings-git-not-found = 未安装
settings-git-repos-section = 工作区仓库与本地提交身份
settings-git-repos-section-about = 为当前工作区及子仓库单独配置本地 user.name 与 user.email 覆写。
settings-git-no-local-workspace = 打开任意本地工作区后，可在此查看 Git 仓库并编辑提交身份。
settings-git-rescan-repos = 重新扫描仓库
settings-git-no-repos-found = 当前工作区内未检测到 Git 仓库。
settings-git-identity-local-tag = 仓库本地
settings-git-identity-global-tag = 全局继承
settings-git-identity-unset = 未配置 git user.name / user.email
settings-git-edit-local = 编辑本地身份…
settings-git-identity-modal-title = 本地 Git 提交身份 — { $repo }
settings-git-name-placeholder = 留空则继承全局 user.name
settings-git-email-placeholder = 留空则继承全局 user.email
settings-git-identity-clear = 清除本地覆写
settings-git-identity-save = 保存本地配置
settings-git-identity-saved = 已更新仓库本地 Git 身份。

settings-perm-scope-global = 全局作用域
settings-perm-scope-project-p1 = 项目作用域（.pi/settings.json · P1）
settings-perm-default-section = 全局默认权限模式
settings-perm-default-section-about = 以规范 kebab-case 写入当前环境 settings.json 的 permissions.defaultMode。
settings-perm-high-risk = 高风险
settings-perm-default-active = 当前默认模式：{ $mode }
settings-perm-default-unset = 使用 Pi 内置默认权限模式。
settings-perm-live-section = 当前会话实时模式
settings-perm-live-section-about = 通过 RPC 立即切换当前聚焦会话的运行权限模式。
settings-perm-live-starting = 正在等待会话（{ $workspace }）启动完成…
settings-perm-legacy-badge = 旧版 Pi
settings-perm-legacy-fallback = 当前会话的 Pi 运行时不支持权限 RPC 能力，升级到 pi-rs 后可实时切换。
settings-perm-live-offline = 当前没有已连接的活动会话，上方全局设置将在下次新建会话时生效。
settings-perm-rules-section = 声明式工具权限规则（Deny > Ask > Allow）
settings-perm-rules-section-about = Deny 规则始终优先于 Ask 与 Allow；连接活动会话时将实时生效并持久化到 settings.json。
settings-perm-bucket-deny = 拒绝（Deny）
settings-perm-bucket-ask = 询问（Ask）
settings-perm-bucket-allow = 允许（Allow）
settings-perm-rule-placeholder = 例如 Bash(rm -rf *) 或 Write(.env*)
settings-perm-rule-empty = 请先输入一条权限规则模式。
settings-perm-add-rule = 添加规则
settings-perm-quick-presets = 快捷预设：
settings-perm-bucket-empty = 该分组下暂无规则。

settings-sessions-queues-section = 消息排队策略
settings-sessions-queues-about = 控制助手运行期间插话（Steering）与追问（Follow-up）消息的投递方式。
settings-sessions-live-badge = 实时生效 + 已落盘
settings-sessions-offline-badge = 离线配置
settings-sessions-live-desc = 修改将立即推送到当前活动会话，并同步写入 settings.json。
settings-sessions-offline-desc = 修改将保存到所选环境的 settings.json，下次启动会话时生效。
settings-sessions-steering = 插话模式（Steering）
settings-sessions-steering-about = 选择逐条投递还是合并投递运行中的插话消息。
settings-sessions-follow-up = 追问模式（Follow-up）
settings-sessions-follow-up-about = 选择回合结束后逐条或一次性投递排队中的追问消息。
settings-sessions-queue-one = 逐条投递
settings-sessions-queue-all = 合并投递
settings-sessions-compaction-section = 自动压缩与自动重试
settings-sessions-compaction-section-about = 配置上下文自动压缩阈值与瞬时网络/接口错误重试策略。
settings-sessions-compaction = 自动压缩上下文
settings-sessions-compaction-about = 接近模型上下文上限时自动摘要早期对话。
settings-sessions-reserve-tokens = 预留输出 Token
settings-sessions-reserve-tokens-about = 触发压缩前为模型下一轮回复预留的 Token 数。
settings-sessions-keep-recent = 保留近期 Token
settings-sessions-keep-recent-about = 压缩时原样保留的最近对话最小 Token 数。
settings-sessions-retry = 自动重试
settings-sessions-retry-about = 遇到临时性网络或限流错误时自动按退避策略重试。
settings-sessions-max-retries = 最大重试次数
settings-sessions-max-retries-about = 上报错误前的最大连续重试次数。
settings-sessions-base-delay = 初始退避延迟
settings-sessions-base-delay-about = 首次重试前等待的基础毫秒数。
settings-sessions-storage-section = 会话安全与存储
settings-sessions-storage-section-about = 管理删除确认开关、只读会话日志目录与已隐藏会话恢复。
settings-sessions-confirm-delete = 删除会话前二次确认
settings-sessions-confirm-delete-about = 永久移除会话文件前弹出确认提示。
settings-sessions-folder-title = 会话存储目录（只读）
settings-sessions-reveal-folder = 打开目录
settings-sessions-hidden-title = 已隐藏会话
settings-sessions-hidden-about = 从侧边栏隐藏的会话仍保存在本地磁盘中，可随时一键恢复。
settings-sessions-restore-hidden = 恢复所有隐藏会话
settings-sessions-hidden-restored = 已恢复全部隐藏会话至侧边栏。
changes-file-too-large = 文件差异体积超过设置的最大 Diff 展示上限。


## 设置中心 P1：通用横幅、特性开关与搜索词条

settings-loading = 正在加载…
settings-preview = 预览
settings-scope-global = 全局（Global）
settings-scope-project = 当前项目
settings-scope-workspace = 工作区预设（{ $name }）
settings-untrusted-project-banner = { $path } 包含尚未信任的项目级资源。信任此项目后即可读取和编辑项目级特性、MCP 服务器、技能与插件。
settings-trust-project-btn = 信任项目
settings-project-trusted-notice = 已信任该项目并写入 trust.json。
settings-pi-rs-only-title = { $feature } 仅支持 pi-rs 运行时
settings-pi-rs-only-desc = 当前所选环境使用的是上游 JS 版 pi，不支持 { $feature }。切换到 pi-rs 环境后即可在此配置。

settings-search-plugins-native = Pi 原生插件
settings-search-plugins-native-desc = 管理通过 pi plugin 安装的原生 Rust 插件
settings-search-plugins-packages = Pi JS 扩展包与 npm 画廊
settings-search-plugins-packages-desc = 安装、更新并搜索 npm pi-package 公开扩展生态
settings-search-providers-custom = 自定义供应商（models.json）
settings-search-providers-custom-desc = 配置 OpenAI 兼容、Anthropic、Gemini、Ollama 或 LM Studio 自定义端点

settings-features-section = 一等运行时特性开关
settings-features-section-about = 按作用域管理 pi-rs 内置能力（内置默认 < 全局 < 项目/工作区预设），修改后重载会话生效。
settings-features-reset-scope = 重置当前作用域
settings-feature-inherit = 恢复继承
settings-feature-default-on = 默认：开
settings-feature-default-off = 默认：关
settings-feature-source-global = 全局覆写
settings-feature-source-project = 项目覆写
settings-feature-source-workspace = 工作区覆写
settings-feature-inherited = 继承默认
settings-feature-inherited-global = 继承全局
settings-feature-overridden-project = 已被项目覆写
settings-feature-overridden-workspace = 已被工作区覆写
settings-feature-skills = 技能系统（Skills）
settings-feature-skills-desc = 扫描 SKILL.md 技能目录并注册 /skill:<name> 斜杠命令。
settings-feature-prompt-templates = 提示词模板（Prompt Templates）
settings-feature-prompt-templates-desc = 从 ~/.pi/agent/prompts 与 .pi/prompts 加载可复用提示词模板。
settings-feature-session-transfer = 会话迁移（Session Transfer）
settings-feature-session-transfer-desc = 允许跨工作区导入、导出或分支迁移会话历史。
settings-feature-memory = 持久化记忆（Memory）
settings-feature-memory-desc = 按需启用的跨会话项目记忆工具与自动召回。
settings-feature-subagents = 子智能体（Subagents）
settings-feature-subagents-desc = 允许 Pi 将并行或隔离的子任务委派给子智能体执行。
settings-feature-schedule = 定时任务（Schedule）
settings-feature-schedule-desc = 按需启用的会话内定时/延迟自动化调度能力。
settings-feature-hashline = Hashline 锚点编辑
settings-feature-hashline-desc = 使用基于内容哈希的行锚点执行高确定性多行文件编辑。


## 设置中心 P1：MCP 与技能目录

settings-filter-all = 全部
settings-refresh = 刷新
settings-edit = 编辑
settings-delete = 删除
settings-confirm-delete = 确认删除
settings-cancel = 取消
settings-save = 保存
settings-reveal = 在访达/资源管理器中显示
settings-show-all-more = 展开其余 { $count } 项…

settings-mcp-section = MCP 服务器列表
settings-mcp-section-about = 管理 mcp.json 中的 stdio 与 Streamable HTTP 服务器，并实时检测连接状态与可用工具。
settings-mcp-add = 添加服务器
settings-mcp-add-title = 添加 MCP 服务器
settings-mcp-edit-title = 编辑 MCP 服务器
settings-mcp-empty = 当前作用域下尚未配置 MCP 服务器。
settings-mcp-probing = 正在检测实时状态…
settings-mcp-scope-override = 项目覆写
settings-mcp-resources = 支持资源
settings-mcp-tools-count = { $count } 个工具
settings-mcp-state-connected = 已连接
settings-mcp-state-needs-auth = 需要授权登录
settings-mcp-state-failed = 连接失败
settings-mcp-state-disabled = 已禁用
settings-mcp-state-pending = 连接中
settings-mcp-state-disconnected = 未连接
settings-mcp-state-configured = 已配置
settings-mcp-exp-codemode = Codemode
settings-mcp-exp-direct = 直连（Direct）
settings-mcp-exp-deferred = 延迟（Deferred）
settings-mcp-exp-hidden = 隐藏（Hidden）
settings-mcp-sign-in = 授权登录
settings-mcp-sign-out = 退出授权
settings-mcp-oauth-waiting = 正在等待 { $name } 的浏览器 OAuth 授权回调…
settings-mcp-oauth-cancel = 取消登录
settings-mcp-oauth-done = 已完成 { $name } 授权登录。
settings-mcp-signed-out = 已清除该 MCP 服务器的 OAuth 凭据。
settings-mcp-no-pi = 当前所选环境尚无就绪的 pi 可执行文件。
settings-mcp-field-name = 服务器名称
settings-mcp-field-desc = 描述（可选）
settings-mcp-desc-placeholder = 简述该服务器提供的能力…
settings-mcp-field-command = 启动命令
settings-mcp-field-args = 启动参数（空格分隔）
settings-mcp-field-cwd = 工作目录（可选）
settings-mcp-cwd-placeholder = 默认为当前项目目录
settings-mcp-field-env = 环境变量（每行一条 KEY=VALUE）
settings-mcp-field-url = Streamable HTTP 地址
settings-mcp-field-bearer-env = Bearer Token 环境变量名（可选）
settings-mcp-field-headers = 自定义请求头（每行一条 Header: Value）

settings-skills-commands-section = 技能斜杠命令
settings-skills-enable-commands = 启用 /skill:<name> 命令补全
settings-skills-enable-commands-desc = 关闭后仅隐藏输入补全建议，手动输入 /skill:<name> 仍可调用。
settings-skills-section = 技能目录
settings-skills-section-about = 自动扫描全局与当前项目目录中的 SKILL.md 技能定义。
settings-skills-search-placeholder = 搜索技能名称或描述…
settings-skills-import = 导入…
settings-skills-import-prompt = 选择要导入的 SKILL.md 文件或技能文件夹
settings-skills-imported = 技能导入成功。
settings-skills-new = 新建技能
settings-skills-new-title = 新建技能
settings-skills-new-name = 技能名称
settings-skills-new-name-placeholder = 例如 Release Helper
settings-skills-new-desc = 技能说明
settings-skills-new-desc-placeholder = 说明 Pi 应在什么场景下使用此技能…
settings-skills-new-body = 指令正文（Markdown）
settings-skills-new-body-placeholder = 编写技能执行步骤…
settings-skills-create-btn = 创建并编辑
settings-skills-empty = 未找到匹配的技能。
settings-skills-manual-only = 仅手动调用
settings-skills-manual-only-desc = 阻止模型自动触发该技能（写入 disable-model-invocation: true）。
settings-skills-shadowed = 已被覆盖
settings-skills-untrusted = 未信任
settings-skills-trash = 移入废纸篓
settings-skills-confirm-trash = 确认移入废纸篓
settings-skills-dirs-section = 技能目录路径
settings-skills-create-open = 创建并打开


## 设置中心 P1：Pi 原生插件、JS 扩展包、npm 画廊与自定义供应商

settings-plugins-install = 安装
settings-plugins-installed = 已安装
settings-plugins-update = 更新
settings-plugins-update-all = 全部更新
settings-plugins-native-about = 管理通过 pi plugin 安装、同步与移除的编译期 Rust 原生插件。
settings-plugins-native-security = 原生插件会在 Pi 进程内加载编译后的动态链接库，请仅安装来自可信来源的插件。
settings-plugins-native-sync = 同步
settings-plugins-native-install-ph = github:owner/repo@tag、registry:id@version、URL 或本地路径…
settings-plugins-native-empty = 当前作用域下尚未安装原生插件。
settings-plugins-js-about = 管理 settings.json 中 packages 列表并通过 pi 执行安装与更新。
settings-plugins-js-node-notice = 当前使用 pi-rs：纯提示词/技能/主题包可直接生效；JS/TS 可执行扩展需要本机具备 Node.js 运行时。
settings-plugins-js-install-ph = npm:包名、git:https://… 或本地路径…
settings-plugins-js-empty = 尚未配置任何 Pi JS 扩展包。
settings-plugins-js-object-badge = 对象配置
settings-plugins-gallery-title = npm pi-package 扩展画廊
settings-plugins-gallery-about = 搜索带有 pi-package 标签的公开 npm 生态扩展包。
settings-plugins-gallery-ph = 搜索 npm pi-package 扩展…
settings-plugins-gallery-search = 搜索
settings-plugins-gallery-empty = 未在 npm 中找到匹配的 pi-package 扩展。

settings-providers-custom-remote-only = 当前所选环境位于远程 SSH 主机 { $host }；自定义供应商（models.json）仅支持编辑本地环境。
settings-providers-custom-unavailable = 当前所选环境没有可用的本地 agent 目录。
settings-providers-custom-add = 添加自定义供应商
settings-providers-custom-add-title = 添加自定义供应商
settings-providers-custom-edit-title = 编辑自定义供应商
settings-providers-custom-empty = models.json 中尚未配置任何自定义供应商。
settings-providers-local-badge = 本地
settings-providers-models-count = { $count } 个模型
settings-providers-presets = 快捷预设（14 套）
settings-providers-field-id = 供应商 ID
settings-providers-field-name = 显示名称（可选）
settings-providers-field-api = API 协议
settings-providers-field-base-url = Base URL
settings-providers-field-api-key = API 密钥或变量引用（本地服务可留空）
settings-providers-key-stored-ph = 已保存密钥（{ $fingerprint }）— 留空保持不变
settings-providers-key-none = 无 API Key
settings-providers-key-masked = 已存密钥（{ $fingerprint }）
settings-providers-clear-key = 清除已存密钥
settings-providers-key-will-clear = 将清除密钥
settings-providers-key-write-only-hint = 推荐使用 $ENV_VAR 或 !command 引用密钥；明文密钥仅写入不回显。
settings-providers-field-models = 模型列表
settings-providers-load-models = 加载模型
settings-providers-load-models-empty = 服务端点返回了 0 个模型。
settings-providers-add-model = 添加模型
settings-providers-model-name-ph = 显示名称（可选）
settings-providers-model-reasoning = 推理
settings-providers-model-vision = 视觉


## 设置中心 P2：用量统计与预算门控（FinOps）

settings-budget-about = 以严格只读模式聚合 budget.db 中的 API 消费与 Token 缓存效率，并配置 budget.json 中的 pi-plugin-budget 门控规则。
settings-budget-status-inactive = 未启用
settings-budget-status-tracking = 仅记录
settings-budget-status-active = 门控生效
settings-budget-status-error = 配置错误
settings-budget-range-cycle = 当前周期
settings-budget-range-7d = 近 7 天
settings-budget-range-30d = 近 30 天
settings-budget-range-all = 全部
settings-budget-config-error-title = budget.json 解析失败（Fail-Closed 安全拦截）
settings-budget-reset-clean = 重置为干净追踪配置
settings-budget-db-error = 无法读取 budget.db：{ $error }
settings-budget-unpriced-banner = 当前范围内有 { $count } 次付费 API 调用未记录单价（$0.00）。
settings-budget-empty-title = 尚未启用用量记录或预算上限
settings-budget-empty-desc = 你可以先开启纯记录模式追踪 Token 与成本，或直接设置按月自动续期的预算上限。
settings-budget-set-monthly = 设置月度预算…
settings-budget-enable-tracking = 仅开启用量记录
settings-budget-period-spend = 当前时间范围内已记录付费消耗
settings-budget-days-left = 剩余 { $days } 天
settings-budget-cycle-scheduled = 未开始
settings-budget-cycle-expired = 已过期
settings-budget-sync-btn = 校准…
settings-budget-window-label = 滑动 { $length } 限速窗：{ $spent } / { $limit }
settings-budget-tokens-total = 总计 { $count } Token
settings-budget-tokens-io = 输入 { $input } · 缓存读 { $cache_read } / 写 { $cache_write } · 输出 { $output }
settings-budget-cache-hit = 缓存命中 { $pct }
settings-budget-calls = { $count } 次调用
settings-budget-calibrated = 账单校准 { $delta }
settings-budget-sub-title = 订阅 / OAuth 用量
settings-budget-sub-excluded = 不计入付费全局上限
settings-budget-sub-est = 估算等值 { $amount }
settings-budget-breakdown-title = 多维消费拆解
settings-budget-dim-provider = 供应商
settings-budget-dim-model = 模型
settings-budget-dim-origin = 来源
settings-budget-dim-daily = 按日趋势
settings-budget-metric-tokens = Token
settings-budget-no-spend-data = 当前时间范围内暂无付费调用记录。
settings-budget-policy-title = 规则与策略
settings-budget-track-usage = 记录 Token 与消费明细
settings-budget-track-usage-desc = 即使未开启预算拦截门控，也持续向 budget.db 写入用量记录。
settings-budget-enforce-gate = 开启预算门控拦截
settings-budget-enforce-gate-desc = 达到周期上限或滑动限速窗上限时自动阻止后续模型调用。
settings-budget-enforce-gate-need-rule = 请先添加全局或供应商预算规则，再开启门控拦截。
settings-budget-warn-at = 预警阈值
settings-budget-warn-at-desc = 用量达到上限的该比例时显示橙色预警刻度并触发告警。
settings-budget-timezone = 周期时区
settings-budget-timezone-desc = 计算自然月及多日滚动周期边界所用的 IANA 时区。
settings-budget-unpriced-policy = 未定价模型策略
settings-budget-unpriced-policy-desc = 当调用的模型缺少计价信息时 pi-plugin-budget 的处理方式。
settings-budget-unpriced-warn = 告警
settings-budget-unpriced-ignore = 忽略
settings-budget-unpriced-block = 拦截
settings-budget-add-global = 添加全局规则
settings-budget-edit-global = 编辑全局规则
settings-budget-add-provider = 添加供应商规则
settings-budget-calibration-title = 账单校准与配置文件
settings-budget-calibration-sync = 对齐服务商实际账单
settings-budget-calibration-sync-desc = 通过 pi -p --no-session 执行 "/budget sync …" 写入校准差值，绝不直接写 budget.db。
settings-budget-sync-invoice = 账单校准…
settings-budget-calibrations-empty = 暂无账单校准记录。
settings-budget-preview-json = 预览 budget.json
settings-budget-reveal-db = 显示 budget.db
settings-budget-modal-global-title = 全局预算规则
settings-budget-modal-provider-title = 供应商预算规则
settings-budget-current-month = 填入本月
settings-budget-field-start = 开始日期（YYYY-MM-DD）
settings-budget-field-end = 结束日期（YYYY-MM-DD）
settings-budget-field-limit = 周期上限（USD）
settings-budget-field-autorenew = 周期结束自动续期
settings-budget-field-autorenew-desc = 自然月或固定天数周期结束后自动滚动到下一周期。
settings-budget-field-win-length = 滑动窗口时长（可选，如 7d / 24h）
settings-budget-field-win-limit = 滑动窗口上限 USD（可选）
settings-budget-err-provider-id = 供应商 ID 不能为空且不能包含空格。
settings-budget-err-limit = 周期上限必须为非负美元金额。
settings-budget-err-window-limit = 滑动窗口上限必须为非负美元金额。
settings-budget-err-window-pair = 滑动窗口时长与上限必须同时填写或同时留空。
settings-budget-scope-global = 全局
settings-budget-sync-title = 账单校准（{ $scope }）
settings-budget-sync-current = 当前已统计周期消耗：{ $amount }
settings-budget-sync-actual-label = 服务商账单实际金额（USD）
settings-budget-sync-delta-preview = 预计写入校准差值：{ $delta }
settings-budget-syncing = 正在校准…
settings-budget-sync-confirm = 执行 /budget sync
settings-budget-synced-notice = 已通过 pi 完成账单校准。
settings-budget-reset-notice = 已将 budget.json 重置为干净追踪配置。
settings-pi-not-ready = 当前所选环境的 Pi 运行时尚未就绪。


## 设置中心 P2：项目与多仓启动上下文洞察

settings-projects-about = 透视项目启动指令文档（AGENTS.md / CLAUDE.md / SYSTEM.md）、Skills XML 目录 Token 占用、多仓状态、历史会话与 MCP 服务器。
settings-projects-no-local = 尚未添加本地项目。请在主窗口打开一个本地项目目录以查看上下文洞察。
settings-projects-whole-folder = 整个目录（{ $count }）
settings-projects-kpi-init = 启动上下文
settings-projects-kpi-window-share = 占 200K 参考窗口的 { $pct }
settings-projects-kpi-sessions = 会话数
settings-projects-kpi-sessions-sub = { $messages } 条消息 · { $size }
settings-projects-kpi-skills = 技能数
settings-projects-kpi-skills-sub = 目录约 { $tokens } Token
settings-projects-kpi-repos = 子仓库数
settings-projects-kpi-trust = 项目信任状态
settings-projects-kpi-trust-sub = 信任：{ $state }
settings-projects-trust-not-required = 无需信任
settings-projects-trust-asked = 待确认
settings-projects-trust-trusted = 已信任
settings-projects-trust-untrusted = 未信任
settings-projects-context-title = 启动初始化上下文
settings-projects-legend-memory = 指令文档 ~{ $tokens } Token
settings-projects-legend-system = 系统提示词 ~{ $tokens } Token
settings-projects-legend-skills = 技能目录 ~{ $tokens } Token
settings-projects-live-title = 活跃会话实时 ContextBudget
settings-projects-live-pending = 等待首轮对话统计
settings-projects-contributors-empty = 未检测到启动指令文档、系统提示词或模型可见技能。
settings-projects-kind-memory = 指令
settings-projects-kind-system = 系统
settings-projects-kind-skills = 技能
settings-projects-inactive = 未生效
settings-projects-repos-title = 子仓库横向对比
settings-projects-repo-dirty = { $count } 项改动
settings-projects-repo-metrics = 启动 ~{ $tokens } Token · { $docs } 份文档 · { $skills } 个项目技能
settings-projects-focused = 当前聚焦
settings-projects-drilldown = 下钻分析
settings-projects-sessions-title = 历史会话盘点
settings-projects-sessions-summary = 共 { $total } 个会话 · { $messages } 条消息 · { $size } · 近 7 天 { $recent } 个 · Worktree { $worktrees } 个
settings-projects-sort-recent = 最近活跃
settings-projects-sort-largest = 体积最大
settings-projects-sessions-empty = 此项目下暂无已记录会话。
settings-projects-open-session = 打开
settings-show-all = 展开全部（{ $count }）
settings-show-less = 收起
settings-projects-skills-title = 技能盘点与启动成本
settings-projects-skills-visible = 模型可见
settings-projects-skills-issues = 异常 / 冲突
settings-projects-mcp-title = 已声明 MCP 服务器
settings-projects-mcp-empty = 当前项目与环境尚未声明任何 MCP 服务器。
settings-projects-preview-mcp = 预览 .pi/mcp.json
settings-projects-manage-mcp = 前往 MCP 管理…


## 设置中心 P2：外观双轨 Color Studio 与 .pie-theme.json 互通

settings-studio-title = 双轨调色工作室（Color Studio）
settings-studio-about = 独立定制 Light 与 Dark 轨道的 26 项 Pie 语义色 Token，支持实时工作区预览、WCAG 2.1 对比度体检与 .pie-theme.json 跨端导入导出。
settings-studio-custom-active = 自定义主题：{ $name }
settings-studio-reset-track = 重置当前轨道
settings-studio-reset-all = 全部重置
settings-studio-wcag-title = WCAG 2.1 体检
settings-studio-wcag-polarity = 背景明暗极性与当前轨道相反
settings-studio-accent-beads = 强调色色珠
settings-studio-clear-token = 恢复该色为预设默认值
settings-studio-show-semantic = 展开 22 项语义 Token
settings-studio-hide-semantic = 收起语义 Token
settings-studio-group-chat = 对话与 Diff
settings-studio-group-markdown = Markdown 排版
settings-studio-group-syntax = 代码语法高亮
settings-studio-group-terminal = 终端配色
settings-studio-save-custom = 另存为自定义主题…
settings-studio-save-name-ph = 输入主题名称（如 Midnight Slate）…
settings-studio-import = 导入 .pie-theme.json…
settings-studio-import-prompt = 选择要导入的 .pie-theme.json 主题文件
settings-studio-export = 导出 .pie-theme.json…
settings-studio-saved-themes = 已保存的自定义主题
settings-studio-apply = 应用
settings-studio-applied = 使用中
settings-studio-saved-notice = 已保存自定义主题「{ $name }」。
settings-studio-imported-notice = 已导入自定义主题「{ $name }」。
settings-studio-exported-notice = 已导出 .pie-theme.json 至 { $path }。
settings-studio-deleted-notice = 已删除自定义主题。
settings-studio-err-name = 请输入有效的主题名称。

settings-projects-scope-dot-pi = 项目（.pi）
settings-projects-scope-ancestor = 上级目录
settings-projects-scope-catalog = 目录清单
settings-projects-reason-worktree-shadow = 已被嵌套链接 Worktree 遮蔽
settings-projects-reason-overridden = 已被项目 .pi/{ $file } 覆盖
settings-projects-reason-untrusted = 项目未信任 — 已跳过 .pi/{ $file }

settings-studio-wcag-text-bg = 正文/背景 { $ratio }:1 { $status }
settings-studio-wcag-accent-bg = 强调/背景 { $ratio }:1 { $status }
settings-studio-tok-accent = 强调色
settings-studio-tok-background = 画布背景
settings-studio-tok-surface = 面板与卡片
settings-studio-tok-foreground = 主文字
settings-studio-tok-user-bubble = 用户气泡
settings-studio-tok-diff-added = Diff 新增
settings-studio-tok-diff-removed = Diff 删除
settings-studio-tok-md-heading = MD 标题
settings-studio-tok-md-link = MD 链接
settings-studio-tok-md-code = MD 行内代码
settings-studio-tok-md-code-bg = MD 代码背景
settings-studio-tok-md-quote = MD 引用文字
settings-studio-tok-md-quote-border = MD 引用竖线
settings-studio-tok-md-hr = MD 分割线
settings-studio-tok-md-list-bullet = MD 列表项符号
settings-studio-tok-syntax-keyword = 关键字
settings-studio-tok-syntax-type = 类型
settings-studio-tok-syntax-string = 字符串
settings-studio-tok-syntax-number = 数字
settings-studio-tok-syntax-comment = 注释
settings-studio-tok-syntax-function = 函数
settings-studio-tok-syntax-attribute = 属性
settings-studio-tok-syntax-variable = 变量
settings-studio-tok-term-bg = 终端背景
settings-studio-tok-term-fg = 终端文字
settings-studio-tok-term-cursor = 终端光标
