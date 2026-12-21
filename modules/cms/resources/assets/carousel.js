// 无脚本时所有横幅都可读。每个广告位独立控制，焦点进入后仅由访客恢复播放。
for (const area of document.querySelectorAll('.cms-placement')) {
    const controls = area.querySelector('[data-controls]')
    if (!controls) continue
    const track = area.querySelector('[data-slides]')
    const slides = Array.from(track.children)
    const toggle = controls.querySelector('[data-play]')
    const current = controls.querySelector('[data-current]')
    const reduced = matchMedia('(prefers-reduced-motion: reduce)')
    let index = 0
    let timer
    function show(step) {
        index = (index + step + slides.length) % slides.length
        slides.forEach((slide, i) => { slide.hidden = i !== index })
        current.textContent = (index + 1) + ' / ' + slides.length
    }
    function play(enabled) {
        clearInterval(timer)
        timer = enabled ? setInterval(() => show(1), 6000) : undefined
        toggle.textContent = enabled ? toggle.dataset.pause : toggle.dataset.play
        current.setAttribute('aria-live', enabled ? 'off' : 'polite')
    }
    const stop = () => play(false)
    function move(step) {
        stop()
        const focused = track.contains(document.activeElement)
        show(step)
        if (focused) slides[index].focus()
    }
    for (const button of controls.querySelectorAll('[data-step]')) {
        button.addEventListener('click', () => move(Number(button.dataset.step)))
    }
    area.addEventListener('keydown', event => {
        if (event.altKey || event.ctrlKey || event.metaKey) return
        if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
            event.preventDefault()
            move(event.key === 'ArrowRight' ? 1 : -1)
        }
    })
    // 触屏点击暂停时，先记住焦点事件前的意图。
    let pointerAction
    toggle.addEventListener('pointerdown', () => { pointerAction = !timer })
    toggle.addEventListener('click', event => {
        play(event.detail && pointerAction !== undefined ? pointerAction : !timer)
        pointerAction = undefined
    })
    area.addEventListener('focusin', stop)
    area.addEventListener('mouseenter', stop)
    reduced.addEventListener('change', stop)
    document.addEventListener('visibilitychange', stop)
    show(0)
    controls.hidden = false
    play(!reduced.matches && !document.hidden && !area.matches(':hover, :focus-within'))
}
