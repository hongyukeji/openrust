import { useState } from 'react'
import { Alert, Button, Input, Modal, Radio, Select, Space, Typography } from 'antd'
import { GlobalOutlined } from '@ant-design/icons'
import { language, moduleText } from './languages'

// 只在支持原生 Temporal 的环境追加换算窗口。普通 UTC 控件仍可独立编辑。
type Instant={toZonedDateTimeISO:(zone:string)=>Zoned;toString:()=>string}
type Local={toZonedDateTime:(zone:string,options:{disambiguation:'earlier'|'later'})=>Zoned;toString:()=>string}
type Zoned={toPlainDateTime:()=>Local;toInstant:()=>Instant;offset:string}
const temporal=(globalThis as typeof globalThis & {Temporal?:{
    Instant:{from:(value:string)=>Instant}
    PlainDateTime:{from:(value:string)=>Local}
}}).Temporal
const localZone=Intl.DateTimeFormat().resolvedOptions().timeZone
const zones=temporal&&typeof Intl.supportedValuesOf==='function'?
    [...new Set([localZone,'UTC',...Intl.supportedValuesOf('timeZone')])].map(value=>({value,label:value})):[]
const gap={
    'zh-Hans':'该时区不存在这个时间','zh-Hant':'此時區沒有這個時間',en:'This time does not exist in this zone.',
    ja:'この時間帯には指定の時刻がありません。',ko:'이 시간대에 존재하지 않는 시각입니다.',
    fr:'Heure inexistante dans ce fuseau.',de:'Diese Ortszeit existiert nicht.',es:'Esta hora no existe en esta zona.',
    pt:'Esta hora não existe neste fuso.',it:'Ora inesistente in questo fuso.',ru:'В этом часовом поясе такого времени нет.',
    ar:'هذا الوقت غير موجود في هذه المنطقة الزمنية',hi:'इस समय क्षेत्र में यह समय नहीं है।',
    id:'Waktu ini tidak ada di zona ini.',vi:'Thời gian này không tồn tại trong múi giờ này.',
    th:'ไม่มีเวลานี้ในเขตเวลานี้',tr:'Bu saat diliminde bu saat yok.',nl:'Deze tijd bestaat niet in deze tijdzone.',
}[language]

function choices(wall:string,zone:string){
    if(!temporal||!wall)return []
    const result=new Map<string,string>()
    try {
        const local=temporal.PlainDateTime.from(wall)
        for(const disambiguation of ['earlier','later'] as const){
            const zoned=local.toZonedDateTime(zone,{disambiguation})
            // 跳时不能移到相邻时刻。重叠时保留两个带偏移量的候选。
            if(zoned.toPlainDateTime().toString()!==local.toString())continue
            const utc=zoned.toInstant().toString()
            if(/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/.test(utc)&&!utc.startsWith('0000'))result.set(utc,zoned.offset)
        }
    }catch{return []}
    return [...result].map(([value,offset])=>({value,label:'UTC'+offset+' → '+value}))
}

export function ZonePicker({value,min,onChange}:{
    value?:string|null;min?:number|string;onChange?:(value:string)=>void
}){
    const [open,setOpen]=useState(false)
    const [zone,setZone]=useState(localZone)
    const [wall,setWall]=useState('')
    const [picked,setPicked]=useState<string>()
    if(!temporal||!zones.length)return <>UTC</>
    const options=open?choices(wall,zone):[]
    const utc=options.length===1?options[0].value:options.find(item=>item.value===picked)?.value
    const tooEarly=utc&&min&&utc<String(min)+'Z'
    function start(){
        let stamp=''
        if(value){
            try{stamp=temporal!.Instant.from(value).toZonedDateTimeISO(zone).toPlainDateTime().toString()}
            catch{return}
        }
        setWall(stamp)
        setPicked(value??undefined)
        setOpen(true)
    }
    return <><span>UTC</span>
        <Button type="text" size="small" icon={<GlobalOutlined/>} aria-label={moduleText.time+' · '+zone}
            onClick={start}/>
        {open&&<Modal open title={moduleText.time+' → UTC'} onCancel={()=>setOpen(false)}
            okButtonProps={{disabled:!utc||!!tooEarly}} onOk={()=>{
                if(utc&&!tooEarly){onChange?.(utc);setOpen(false)}
            }}>
            <Space orientation="vertical" style={{width:'100%'}} data-zone={zone}>
                <Select showSearch={{optionFilterProp:'label'}} aria-label="IANA" style={{width:'100%'}} value={zone}
                    options={zones} onChange={z=>{setZone(z);setPicked(undefined)}}/>
                <Input aria-label={zone} type="datetime-local" step={1} value={wall}
                    onChange={e=>{setWall(e.target.value);setPicked(undefined)}}/>
                {!!wall&&!options.length&&<Alert type="warning" title={gap}/>}
                {options.length===1&&<Typography.Text dir="ltr">{options[0].label}</Typography.Text>}
                {options.length>1&&<Radio.Group value={picked} onChange={e=>setPicked(e.target.value)}
                    options={options}/>}
                {!!tooEarly&&<Alert type="warning" title={'UTC ≥ '+min+'Z'}/>}
            </Space>
        </Modal>}
    </>
}
