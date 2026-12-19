import { useRef, type ComponentProps, type PointerEvent } from 'react'
import { language } from './languages'
import { usePreference } from './navigation'

const hint={
    'zh-Hans':'拖动或按左右键调宽，双击重置','zh-Hant':'拖曳或按左右鍵調寬，按兩下重設',
    en:'Drag or use arrow keys to resize. Double-click to reset.',
    ja:'ドラッグか矢印キーで幅を変更、ダブルクリックでリセット',ko:'끌거나 화살표 키로 너비 조정, 두 번 클릭하여 초기화',
    fr:'Glissez ou utilisez les flèches. Double-cliquez pour réinitialiser.',
    de:'Ziehen oder Pfeiltasten nutzen. Doppelklick zum Zurücksetzen.',
    es:'Arrastre o use las flechas. Doble clic para restablecer.',
    pt:'Arraste ou use as setas. Clique duas vezes para repor.',
    it:'Trascina o usa le frecce. Doppio clic per ripristinare.',
    ru:'Перетащите или используйте стрелки. Двойной щелчок для сброса.',
    ar:'اسحب أو استخدم الأسهم لتغيير العرض. انقر مرتين لإعادة الضبط.',
    hi:'चौड़ाई के लिए खींचें या तीर कुंजियाँ दबाएँ। रीसेट करने के लिए डबल क्लिक करें।',
    id:'Seret atau gunakan tombol panah. Klik dua kali untuk mengatur ulang.',
    vi:'Kéo hoặc dùng phím mũi tên. Nhấp đúp để đặt lại.',
    th:'ลากหรือใช้ปุ่มลูกศรเพื่อปรับความกว้าง ดับเบิลคลิกเพื่อรีเซ็ต',
    tr:'Sürükleyin veya ok tuşlarını kullanın. Sıfırlamak için çift tıklayın.',
    nl:'Sleep of gebruik de pijltjestoetsen. Dubbelklik om te herstellen.',
}[language]

const min=80
const max=800
const clamp=(n:number)=>Math.max(min,Math.min(max,Math.round(n)))

type Sizing={label:string; set:(width?:number)=>void}

export function useColumnWidths(scope:string){
    const [saved,save]=usePreference('widths.'+scope,'{}')
    const widths:Record<string,number>=Object.create(null)
    try {
        for(const [key,value] of Object.entries(JSON.parse(saved)??{})) {
            if(typeof value==='number'&&Number.isInteger(value)&&value>=min&&value<=max)widths[key]=value
        }
    } catch { /* 损坏的本地偏好不影响表格。 */ }
    return (name:string,label:string)=>({
        width:widths[name]??(name==='id'?84:undefined),
        onHeaderCell:()=>({
            className:'resizable-column',
            sizing:{label,set:(width?:number)=>{
                if(width===undefined)delete widths[name]
                else widths[name]=clamp(width)
                save(JSON.stringify(widths))
            }}
        })
    })
}

type HeaderProps=ComponentProps<'th'>&{sizing?:Sizing}
export function ResourceHeader({sizing,children,...props}:HeaderProps) {
    return <th {...props}>{children}{sizing&&<Handle {...sizing}/>}</th>
}

function observeSize(el:HTMLSpanElement|null){
    const cell=el?.parentElement
    if(!el||!cell)return
    const measure=()=>el.setAttribute('aria-valuenow',String(clamp(cell.offsetWidth)))
    measure()
    const observer=new ResizeObserver(measure)
    observer.observe(cell)
    return ()=>observer.disconnect()
}

function Handle({label,set}:Sizing) {
    const drag=useRef<{id:number;x:number;width:number}|undefined>(undefined)
    const direction=(el:HTMLElement)=>getComputedStyle(el).direction==='rtl'?-1:1
    function move(event:PointerEvent<HTMLSpanElement>,finish=false){
        const start=drag.current
        if(!start||event.pointerId!==start.id)return
        const el=event.currentTarget
        const sign=direction(el)
        const target=clamp(start.width+(event.clientX-start.x)*sign)
        el.style.transform='translateX('+(target-start.width)*sign+'px)'
        if(finish&&Math.abs(event.clientX-start.x)>2)set(target)
    }
    return <span className="column-grip" role="separator" tabIndex={0} aria-orientation="vertical"
        aria-label={label} aria-valuemin={min} aria-valuemax={max}
        ref={observeSize} title={hint} aria-description={hint}
        onKeyDown={e=>{
            e.stopPropagation()
            const cell=e.currentTarget.parentElement
            if(!cell)return
            if(e.key==='Delete'||e.key==='Backspace')set()
            else if(e.key==='ArrowRight'||e.key==='ArrowLeft')
                set(cell.offsetWidth+direction(cell)*(e.key==='ArrowRight'?16:-16))
            else return
            e.preventDefault()
        }}
        onClick={e=>e.stopPropagation()}
        onDoubleClick={e=>{e.stopPropagation();set()}}
        onPointerDown={e=>{
            if(e.button!==0||!e.isPrimary)return
            e.stopPropagation()
            const el=e.currentTarget
            if(!el.parentElement)return
            drag.current={id:e.pointerId,x:e.clientX,width:el.parentElement.offsetWidth}
            el.setPointerCapture(e.pointerId)
            el.classList.add('dragging')
        }}
        onPointerMove={e=>move(e)}
        onPointerUp={e=>move(e,true)}
        onLostPointerCapture={e=>{
            drag.current=undefined
            e.currentTarget.classList.remove('dragging')
            e.currentTarget.style.transform=''
        }}/>
}
