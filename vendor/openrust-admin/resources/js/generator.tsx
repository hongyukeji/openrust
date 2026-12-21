import { useState } from 'react'
import { Alert, Button, Card, Descriptions, Form, Input, Select, Tag, Typography } from 'antd'
import { CodeOutlined, DownloadOutlined } from '@ant-design/icons'
import { language, moduleText } from './languages'
import type { Request } from './roles'

const [title,model,moduleName,preview,omit,search,table,relations,permissions,create,same,conflict,failed]={
    'zh-Hans':['CRUD 生成器','模型','模块','预览源码','排除字段','搜索列','数据表','关联','权限','新建','内容相同','冲突行','请核对已编译的模型、迁移、字段和源码目录。'],
    'zh-Hant':['CRUD 產生器','模型','模組','預覽原始碼','排除欄位','搜尋欄','資料表','關聯','權限','新增','內容相同','衝突行','請核對已編譯的模型、遷移、欄位及原始碼目錄。'],
    en:['CRUD generator','Model','Module','Preview source','Exclude fields','Search columns','Table','Relations','Permissions','New','Identical','Conflict at line','Check the compiled model, migrations, fields and source directory.'],
    ja:['CRUD 生成','モデル','モジュール','ソースを確認','除外する項目','検索列','テーブル','関連','権限','新規','同一','競合行','モデル、移行、列、ソースを確認してください。'],
    ko:['CRUD 생성기','모델','모듈','소스 미리보기','제외 필드','검색 열','테이블','관계','권한','새 파일','동일','충돌 행','모델, 마이그레이션, 필드와 소스를 확인하세요.'],
    fr:['Générateur CRUD','Modèle','Module','Aperçu du code','Champs exclus','Colonnes de recherche','Table','Relations','Droits','Nouveau','Identique','Conflit ligne','Vérifiez le modèle, les migrations, les champs et le code.'],
    de:['CRUD-Generator','Modell','Modul','Quelltext ansehen','Ausschließen','Suchspalten','Tabelle','Beziehungen','Rechte','Neu','Identisch','Konflikt in Zeile','Modell, Migrationen, Felder und Quelltext prüfen.'],
    es:['Generador CRUD','Modelo','Módulo','Ver código','Excluir campos','Columnas de búsqueda','Tabla','Relaciones','Permisos','Nuevo','Idéntico','Conflicto en línea','Revise el modelo, las migraciones, los campos y el código.'],
    pt:['Gerador CRUD','Modelo','Módulo','Ver código','Excluir campos','Colunas de busca','Tabela','Relações','Permissões','Novo','Idêntico','Conflito na linha','Confira o modelo, as migrações, os campos e o código.'],
    it:['Generatore CRUD','Modello','Modulo','Anteprima codice','Escludi campi','Colonne di ricerca','Tabella','Relazioni','Permessi','Nuovo','Identico','Conflitto alla riga','Verifica modello, migrazioni, campi e codice.'],
    ru:['Генератор CRUD','Модель','Модуль','Просмотр кода','Исключить поля','Столбцы поиска','Таблица','Связи','Права','Новый','Совпадает','Конфликт в строке','Проверьте модель, миграции, поля и код.'],
    ar:['مولد CRUD','النموذج','الوحدة','معاينة الشيفرة','استبعاد الحقول','أعمدة البحث','الجدول','العلاقات','الأذونات','جديد','مطابق','تعارض في السطر','تحقق من النموذج والترحيلات والحقول والمصدر.'],
    hi:['CRUD जनरेटर','मॉडल','मॉड्यूल','कोड देखें','फ़ील्ड हटाएँ','खोज कॉलम','तालिका','संबंध','अनुमतियाँ','नया','समान','अंतर की पंक्ति','मॉडल, माइग्रेशन, फ़ील्ड और कोड जाँचें।'],
    id:['Generator CRUD','Model','Modul','Pratinjau kode','Kecualikan bidang','Kolom pencarian','Tabel','Relasi','Izin','Baru','Identik','Konflik di baris','Periksa model, migrasi, bidang, dan kode.'],
    vi:['Tạo CRUD','Mô hình','Mô đun','Xem mã','Bỏ trường','Cột tìm kiếm','Bảng','Quan hệ','Quyền','Mới','Giống nhau','Xung đột ở dòng','Kiểm tra mô hình, di chuyển, trường và mã.'],
    th:['สร้าง CRUD','โมเดล','โมดูล','ตัวอย่างโค้ด','ยกเว้นฟิลด์','คอลัมน์ค้นหา','ตาราง','ความสัมพันธ์','สิทธิ์','ใหม่','เหมือนกัน','ขัดแย้งที่บรรทัด','ตรวจสอบโมเดล การย้ายข้อมูล ฟิลด์ และโค้ด'],
    tr:['CRUD üretici','Model','Modül','Kodu önizle','Alanları hariç tut','Arama sütunları','Tablo','İlişkiler','İzinler','Yeni','Aynı','Çakışan satır','Model, geçişler, alanlar ve kodu denetleyin.'],
    nl:['CRUD-generator','Model','Module','Codevoorbeeld','Velden uitsluiten','Zoekkolommen','Tabel','Relaties','Rechten','Nieuw','Identiek','Conflict op regel','Controleer het model, de migraties, velden en broncode.']
}[language]

export const generatorLabel=title
type Generated={
    command:string;source:string;path:string;declarations:string[];status:'new'|'identical'|'conflict';line?:number
    table:string;connection:string;relations:string[];ability:string;search:string[]
    fields:{name:string;searchable:boolean}[]
}

export function Generator({request}:{request:Request}) {
    const [form]=Form.useForm()
    const params=new URLSearchParams(location.search)
    const initialValues={model:params.get('model')??undefined,module:params.get('module')??undefined}
    const [data,show]=useState<Generated>()
    const [choices,populate]=useState<Generated['fields']>()
    const [error,report]=useState('')
    const [busy,wait]=useState(false)
    const exclude:string[]=Form.useWatch('exclude',form)??[]
    function changed(fields:Record<string,unknown>){
        show(undefined)
        report('')
        if('model' in fields||'module' in fields){
            populate(undefined)
            form.setFieldsValue({exclude:[],search:undefined})
        }else if('exclude' in fields){
            const current:string[]=form.getFieldValue('search')??[]
            form.setFieldValue('search',current.filter(key=>!form.getFieldValue('exclude').includes(key)))
        }
    }
    async function generate(values:Record<string,unknown>){
        wait(true)
        show(undefined)
        report('')
        try{
            const {data:result}=await request<Generated>('dashboard/generator','POST',values)
            populate(result.fields)
            form.setFieldValue('search',result.search)
            show(result)
        }catch(e){
            report((e as Error).message)
        }finally{wait(false)}
    }
    function download(result:Generated) {
        const a=document.createElement('a')
        const url=URL.createObjectURL(new Blob([result.source],{type:'text/plain;charset=utf-8'}))
        a.href=url
        a.download=result.path.split('/').pop()!
        a.click()
        setTimeout(()=>URL.revokeObjectURL(url),1000)
    }
    return <Card className="resource-generator">
        <Form form={form} initialValues={initialValues} layout="vertical" onFinish={generate} onValuesChange={changed} disabled={busy}>
            <Form.Item label={model} name="model" rules={[{required:true,pattern:/^[A-Z][A-Za-z0-9]{0,99}$/}]}><Input placeholder="Article"/></Form.Item>
            <Form.Item label={moduleName} name="module" normalize={v=>v||undefined} rules={[{pattern:/^[a-zA-Z][a-zA-Z0-9_]{0,99}$/}]}><Input placeholder="Blog" allowClear/></Form.Item>
            {choices&&<>
                <Form.Item name="exclude" label={omit}><Select mode="multiple" allowClear options={choices.map(c=>({value:c.name,label:c.name}))}/></Form.Item>
                <Form.Item name="search" label={search}><Select mode="multiple" allowClear options={choices.filter(c=>c.searchable&&!exclude.includes(c.name)).map(c=>({value:c.name,label:c.name}))}/></Form.Item>
            </>}
            <Button type="primary" icon={<CodeOutlined/>} htmlType="submit" loading={busy}>{preview}</Button>
        </Form>
        {error&&<Alert style={{marginTop:16}} type="error" title={failed} description={error}/>}
        {data&&<div style={{marginTop:16,overflowWrap:'anywhere'}}>
            <Descriptions size="small" column={1} bordered items={[
                {label:table,children:<code>{data.connection} · {data.table}</code>},
                {label:relations,children:data.relations.join(', ')||'—'},
                {label:permissions,children:<code>{data.ability}.*</code>},
                {label:moduleText.file,children:<>
                    <Tag color={data.status==='conflict'?'warning':'success'}>{data.status==='new'?create:data.status==='identical'?same:conflict+' '+data.line}</Tag>
                    {[data.path,...data.declarations].map(p=><div key={p}><code>{p}</code></div>)}
                </>},
                {label:'CLI',children:<Typography.Text code copyable={{text:data.command}}>{data.command}</Typography.Text>}
            ]}/>
            <Button style={{marginBlock:12}} icon={<DownloadOutlined/>} onClick={()=>download(data)}>{moduleText.downloadFile}</Button>
            <Typography.Paragraph copyable={{text:data.source}}><pre dir="ltr" style={{maxHeight:480,overflow:'auto',whiteSpace:'pre-wrap'}}>{data.source}</pre></Typography.Paragraph>
        </div>}
    </Card>
}
