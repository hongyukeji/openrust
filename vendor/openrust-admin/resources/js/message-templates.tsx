import {useEffect,useState} from 'react'
import {Alert,Button,Card,Drawer,Empty,Form,Input,Pagination,Popconfirm,Select,Space,Tag} from 'antd'
import {language,rowText,text} from './languages'
import type {Request} from './roles'

const [heading,add,keyName,locale,channel,title,body,parameters,edit,preview,trial,publish,history,enable,disable,enabled,disabled,sendNote,success,version,help,all,unavailable]=language==='zh-Hans'?
    ['消息模板','新建模板','模板键','语言','渠道','标题','正文','变量','编辑草稿','预览','试发给自己','发布版本','版本记录','启用','停用','已启用','已停用','仅发送到当前账号，外部渠道可能产生费用。','试发已受理','版本','在标题或正文中写 {{name}}，在变量中输入 name 并按回车。','全部','当前构建不支持该渠道']:
    language==='zh-Hant'?
    ['訊息範本','新增範本','範本鍵','語言','渠道','標題','內文','變數','編輯草稿','預覽','試發給自己','發佈版本','版本記錄','啟用','停用','已啟用','已停用','僅傳送至目前帳號，外部渠道可能產生費用。','試發已受理','版本','在標題或內文中寫 {{name}}，在變數中輸入 name 並按 Enter。','全部','目前版本不支援此渠道']:
    ['Message templates','New template','Template key','Language','Channel','Title','Body','Variables','Edit draft','Preview','Send to myself','Publish version','Versions','Enable','Disable','Enabled','Disabled','Send only to your account. External charges may apply.','Test accepted','Version','Use {{name}} in the title or body. Type name under Variables and press Enter.','All','Unavailable in this build']
type Definition={title:string;body:string;variables:string[]}
type Entry={code:string;locale:string;channel:string}
type Template=Entry&{id:number;revision:number;version:number;enabled:boolean;available:boolean;draft:Definition}
type Published={version:number;published_at:number;definition:Definition}
type Panel={kind:'edit';row?:Template}|{kind:'preview'|'history';row:Template}
const labels={database:language==='zh-Hans'?'站内信':language==='zh-Hant'?'站內信':'Inbox',mail:'SMTP',sms:'SMS'}
const url='message-templates'
const when=(row:Template)=>url+'/'+row.id
function content(d:Pick<Definition,'title'|'body'>){
    return <div style={{overflowWrap:'anywhere'}}><strong>{d.title}</strong><p style={{whiteSpace:'pre-wrap'}}>{d.body}</p></div>
}
function Pages({page,total,go}:{page:number;total:number;go:(p:number)=>void}){
    return total>20?<Pagination simple current={page} pageSize={20} total={total} onChange={go} showSizeChanger={false}/>:null
}
export function MessageTemplates({request,abilities}:{request:Request;abilities:string[]}){
    const [items,set]=useState<Template[]>([])
    const [status,filter]=useState('')
    const [via,choose]=useState('')
    const [lang,find]=useState('')
    const [page,go]=useState(1)
    const [total,size]=useState(0)
    const [nonce,reload]=useState(0)
    const [error,fail]=useState('')
    const [loading,load]=useState(true)
    const [busy,saving]=useState(false)
    const [panel,open]=useState<Panel>()
    const [archive,store]=useState<Published[]>([])
    const [past,turn]=useState(1)
    const [count,measure]=useState(0)
    const [result,render]=useState<Pick<Definition,'title'|'body'>>()
    const [sent,accept]=useState(false)
    const [form]=Form.useForm()
    const refresh=()=>reload(n=>n+1)
    const channels=Object.entries(labels).map(([value,label])=>({value,label}))
    const allowed=channels.filter(c=>c.value==='database'||abilities.includes('admin.settings.ui_'+c.value+'.update'))
    useEffect(()=>{
        let active=true
        const query=new URLSearchParams({page:String(page)})
        if(lang)query.set('locale',lang)
        if(via)query.set('channel',via)
        if(status)query.set('enabled',status)
        set([]);fail('');load(true)
        request<Template[]>(url+'?'+query).then(r=>{
            if(active){set(r.data);size(r.meta!.total);if(page>1&&!r.data.length)go(1)}
        }).catch(e=>{if(active)fail(e.message)}).finally(()=>{if(active)load(false)})
        return ()=>{active=false}
    },[request,nonce,lang,via,status,page])
    useEffect(()=>{
        if(panel?.kind!=='history')return
        let active=true
        store([])
        request<Published[]>(when(panel.row)+'/versions?page='+past).then(r=>{
            if(active){store(r.data);measure(r.meta!.total)}
        }).catch(e=>{if(active)fail(e.message)})
        return ()=>{active=false}
    },[request,panel,past])
    const reset=()=>{render(undefined);accept(false);fail('')}
    function begin(next:Panel){
        reset();turn(1);measure(0);store([]);open(next)
        form.resetFields()
        if(next.kind==='edit')form.setFieldsValue(next.row?next.row.draft:{channel:'database',locale:language,variables:[]})
    }
    async function write(path:string,data:object,method='PATCH'){
        saving(true);reset()
        try{
            await request(path,method,data)
            open(undefined)
            if(method==='POST'){filter('');choose('');find('');go(1)}
            refresh()
        }catch(e){fail((e as Error).message)}
        finally{saving(false)}
    }
    async function show(row:Template,submit:boolean){
        const values=await form.validateFields()
        saving(true);fail('');accept(false)
        try{
            const r=await request<Definition>(when(row)+(submit?'/test':'/preview'),'POST',{revision:row.revision,values})
            if(submit)accept(true)
            else render(r.data)
        }catch(e){fail((e as Error).message)}
        finally{saving(false)}
    }
    const alert=error&&<Alert type="error" title={error}/>
    return <Card className="message-templates" title={heading} extra={<Button onClick={refresh}>{text.refresh}</Button>}>
        <Space wrap>
            <Button type="primary" onClick={()=>begin({kind:'edit'})}>{add}</Button>
            <Select aria-label={channel} value={via} options={[{label:all,value:''},...channels]} style={{width:132}} onChange={v=>{choose(v);go(1)}}/>
            <Select value={status} options={[{label:all,value:''},{label:enabled,value:'1'},{label:disabled,value:'0'}]} style={{width:132}} onChange={v=>{filter(v);go(1)}}/>
            <Input.Search key={lang} defaultValue={lang} allowClear placeholder={locale} onSearch={v=>{find(v.trim());go(1)}}/>
        </Space>
        {!panel&&alert}
        {!items.length&&!loading&&!error&&<Empty image={Empty.PRESENTED_IMAGE_SIMPLE}/>}
        {items.map(row=><Card key={row.id} size="small" style={{marginTop:12}}>
            <Space wrap><Tag color={row.enabled?'green':undefined}>{row.enabled?enabled:disabled}</Tag><b style={{overflowWrap:'anywhere'}}>{row.code}</b>{row.locale}{row.channel}{version} {row.version}</Space>
            {!row.available&&<Alert title={unavailable} type="warning"/>}
            {content(row.draft)}
            <Space wrap>
                <Button onClick={()=>begin({kind:'edit',row})}>{edit}</Button>
                <Button onClick={()=>begin({kind:'preview',row})}>{preview}</Button>
                <Popconfirm title={publish+'?'} onConfirm={()=>write(when(row),{action:'publish',revision:row.revision})}><Button disabled={busy||!row.available}>{publish}</Button></Popconfirm>
                {row.version>0&&<><Button onClick={()=>begin({kind:'history',row})}>{history}</Button>
                    <Button disabled={busy||(!row.available&&!row.enabled)} onClick={()=>write(when(row),{action:'enable',revision:row.revision,enabled:!row.enabled})}>{row.enabled?disable:enable}</Button></>}
            </Space>
        </Card>)}
        <Pages page={page} go={go} total={total}/>
        <Drawer forceRender title={panel?.kind==='preview'?preview:panel?.kind==='history'?history:panel?.row?edit:add} open={!!panel} onClose={()=>{if(!busy){open(undefined);reset()}}}>
            {alert}
            {panel?.kind==='history'?<>
                {archive.map(v=><Card key={v.version} size="small" title={version+' '+v.version}>
                    <small>{new Date(v.published_at*1000).toLocaleString()}</small>{content(v.definition)}
                </Card>)}
                <Pages page={past} total={count} go={turn}/>
            </>:<Form form={form} layout="vertical" preserve={false} onValuesChange={reset} onFinish={data=>{
                if(panel?.kind==='preview')return show(panel.row,false)
                if(panel?.row)return write(when(panel.row),{action:'edit',revision:panel.row.revision,draft:data})
                const {code,locale,channel,...draft}=data
                return write(url,{code,locale,channel,draft},'POST')
            }}>
                {panel?.kind==='edit'&&<>
                    {!panel.row&&<>
                        <Form.Item name="code" label={keyName} rules={[{required:true,pattern:/^[a-z0-9_-]{1,64}$/}]}><Input/></Form.Item>
                        <Form.Item name="locale" label={locale} rules={[{required:true}]}><Input maxLength={35}/></Form.Item>
                        <Form.Item name="channel" label={channel} rules={[{required:true}]}><Select options={allowed}/></Form.Item>
                    </>}
                    <Form.Item name="title" label={title} rules={[{required:true}]}><Input maxLength={160}/></Form.Item>
                    <Form.Item name="body" label={body} rules={[{required:true}]}><Input.TextArea rows={5} maxLength={20000}/></Form.Item>
                    <Form.Item name="variables" label={parameters} extra={help}><Select mode="tags" maxCount={32}/></Form.Item>
                    <Button loading={busy} type="primary" htmlType="submit">{rowText.save}</Button>
                </>}
                {panel?.kind==='preview'&&<>
                    {panel.row.draft.variables.map(name=><Form.Item key={name} label={name} name={name} rules={[{required:true,whitespace:true}]}><Input maxLength={1000}/></Form.Item>)}
                    <Button type="primary" loading={busy} htmlType="submit">{preview}</Button>
                    {result&&<>{content(result)}
                        <Popconfirm title={sendNote} onConfirm={()=>show(panel.row,true)}>
                            <Button disabled={busy||sent||!panel.row.available||!allowed.some(c=>c.value===panel.row.channel)}>{trial}</Button>
                        </Popconfirm>
                    </>}
                    {sent&&<Alert type="success" title={success}/>}
                </>}
            </Form>}
        </Drawer>
    </Card>
}
