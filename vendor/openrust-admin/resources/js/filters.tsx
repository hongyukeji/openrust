import { useState } from 'react'
import { Button, Input, Popover, Space } from 'antd'
import { DeleteOutlined, FilterOutlined } from '@ant-design/icons'
import { language, rowText } from './languages'
import { usePreference } from './navigation'

const label = {
    'zh-Hans':'保存的筛选','zh-Hant':'儲存的篩選',en:'Saved filters',ja:'保存済みフィルター',
    ko:'저장된 필터',fr:'Filtres enregistrés',de:'Gespeicherte Filter',es:'Filtros guardados',
    pt:'Filtros guardados',it:'Filtri salvati',ru:'Сохранённые фильтры',ar:'عوامل التصفية المحفوظة',
    hi:'सहेजे गए फ़िल्टर',id:'Filter tersimpan',vi:'Bộ lọc đã lưu',th:'ตัวกรองที่บันทึกไว้',
    tr:'Kayıtlı filtreler',nl:'Opgeslagen filters',
}[language]

export const [columnMatch,matchAll,matchAny]={
    'zh-Hans':['逐列关键词','全部匹配','任一匹配'],'zh-Hant':['逐欄關鍵字','全部符合','任一符合'],
    en:['Column keywords','Match all','Match any'],ja:['列のキーワード','すべて一致','いずれか一致'],
    ko:['열 키워드','모두 일치','하나 이상 일치'],fr:['Mots-clés par colonne','Tous','Au moins un'],
    de:['Spaltensuche','Alle Treffer','Mindestens ein Treffer'],es:['Términos por columna','Todos','Al menos uno'],
    pt:['Termos por coluna','Todos','Pelo menos um'],it:['Parole per colonna','Tutte','Almeno una'],
    ru:['Поиск по столбцам','Все слова','Любое слово'],ar:['كلمات الأعمدة','مطابقة الكل','مطابقة أي كلمة'],
    hi:['कॉलम के शब्द','सभी मिलें','कोई भी मिले'],id:['Kata kunci kolom','Semua cocok','Salah satu cocok'],
    vi:['Từ khóa theo cột','Khớp tất cả','Khớp bất kỳ'],th:['คำค้นแต่ละคอลัมน์','ตรงทั้งหมด','ตรงอย่างน้อยหนึ่งคำ'],
    tr:['Sütun anahtar sözcükleri','Tümü eşleşsin','Herhangi biri eşleşsin'],nl:['Zoektermen per kolom','Alle termen','Minstens één term'],
}[language]

type Preset = {name:string; query:string}
type Props = {
    scope:string
    query?:string
    destination:(query:string)=>URL | undefined
}

function read(value:string):Preset[] {
    try {
        const entries:unknown = JSON.parse(value)
        if(Array.isArray(entries))return entries.filter(item=>item && typeof item.name==='string'
            && item.name.length<=40 && item.name.trim() && typeof item.query==='string'
            && item.query.length<=8192).slice(0,10)
    } catch { /* 浏览器内的旧值或损坏数据不影响列表。 */ }
    return []
}

export function SavedFilters({scope,query,destination}:Props) {
    const [stored,save] = usePreference('filters.'+scope,'[]')
    const entries = read(stored)
    const [input,setInput] = useState('')
    const name = input.trim()
    const allowed = name && entries.length<10 && !entries.some(item=>item.name===name)
        && query && query.length<=8192 && destination(query)
    return <Popover trigger="click" placement="bottomRight" title={label} content={
        <Space orientation="vertical" className="saved-filters" style={{maxWidth:'min(280px,75vw)'}}>
            {entries.map((entry,index)=>{
                const url=destination(entry.query)
                return <div key={index} style={{display:'flex'}}>
                    <Button type="link" disabled={!url} href={url?.href} style={{minWidth:0,flex:1}}>
                        <span style={{overflow:'hidden',textOverflow:'ellipsis'}}>{entry.name}</span>
                    </Button>
                    <Button icon={<DeleteOutlined/>} aria-label={rowText.remove+' '+entry.name}
                        onClick={()=>save(JSON.stringify(entries.filter((_,i)=>i!==index)))}/>
                </div>
            })}
            <Space.Compact block>
                <Input aria-label={label} placeholder={label} maxLength={40} value={input}
                    onChange={event=>setInput(event.target.value)}/>
                <Button type="primary" disabled={!allowed} onClick={()=>{
                    save(JSON.stringify([...entries,{name,query}]))
                    setInput('')
                }}>{rowText.save}</Button>
            </Space.Compact>
        </Space>
    }>
        <Button icon={<FilterOutlined/>} title={label} aria-label={label}/>
    </Popover>
}
