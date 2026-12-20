import { useEffect, useRef, useState } from 'react'
import { Alert, Button, Card, Form, Input, Popconfirm, Space, Typography } from 'antd'
import { accountText } from './navigation'
import { language, text } from './languages'

export type FactorRoutes = Record<'password'|'status'|'enable'|'disable'|'secret'|'codes'|'confirm'|'regenerate', string>
type Send = <T>(url:string, method?:string, body?:unknown) => Promise<{data:T}>
type Status = {enabled:boolean; confirmation_required:boolean}

const [title,manage,on,off,pending,enable,disable,reset,warning,instruction,save,close,failed,resume] =
    language==='zh-Hans' ? ['双因素认证','验证密码并管理','已启用','未启用','等待验证','设置验证器','停用双因素认证','重新生成恢复码','旧恢复码将立即失效，确认继续吗？','在验证器中手动添加以下密钥，输入动态验证码。','请离线妥善保存这些一次性恢复码。本页关闭后不再展示。','关闭','操作未完成，请重新验证密码并核对状态。','继续设置'] :
    language==='zh-Hant' ? ['雙因素驗證','驗證密碼並管理','已啟用','未啟用','等待驗證','設定驗證器','停用雙因素驗證','重新產生復原碼','舊復原碼將立即失效，確認繼續嗎？','在驗證器中手動新增以下密鑰，輸入動態驗證碼。','請離線妥善保存這些一次性復原碼。本頁關閉後不再顯示。','關閉','操作未完成，請重新驗證密碼並核對狀態。','繼續設定'] :
    ['Two-factor authentication','Verify password and manage','Enabled','Disabled','Pending verification','Set up authenticator','Disable two-factor authentication','Regenerate recovery codes','Existing recovery codes will stop working. Continue?','Enter this key manually in your authenticator, then enter its verification code.','Keep these one-time recovery codes offline. This page will not show them again after you close it.','Close','Action incomplete. Verify your password again to check the current status.','Resume setup']

export function TwoFactor({routes,send}:{routes:FactorRoutes; send:Send}) {
    const [status,setStatus]=useState<Status>()
    const [key,setKey]=useState('')
    const [codes,setCodes]=useState<string[]>([])
    const [error,setError]=useState(false)
    const [busy,setBusy]=useState(false)
    const generation=useRef(0)
    const [form]=Form.useForm()

    function clear() {
        generation.current++
        form.resetFields()
        setKey('');setCodes([]);setError(false);setStatus(undefined);setBusy(false)
    }

    useEffect(()=>{
        window.addEventListener('pagehide',clear)
        return ()=>{ generation.current++;window.removeEventListener('pagehide',clear) }
    },[])
    useEffect(()=>{
        if (!status) return
        const timer=window.setTimeout(clear,120000)
        return ()=>window.clearTimeout(timer)
    },[status])

    async function perform(action:'open'|'setup'|'confirm'|'disable'|'regenerate', value?:string) {
        if(busy)return
        const turn=++generation.current
        setBusy(true);setError(false)
        form.resetFields()
        try {
            if(action==='open')await send(routes.password,'POST',{password:value})
            if(action==='confirm')await send(routes.confirm,'POST',{code:value})
            if(action==='disable')await send(routes.disable,'DELETE')
            if(action==='regenerate')await send(routes.regenerate,'POST',{})
            if(turn!==generation.current)return
            let current=(await send<Status>(routes.status)).data
            if(turn!==generation.current)return
            if(action==='setup'&&!current.enabled) {
                if(!current.confirmation_required)await send(routes.enable,'POST',{})
                if(turn!==generation.current)return
                current=(await send<Status>(routes.status)).data
                if(turn!==generation.current)return
                const secret=(await send<{secretKey:string}>(routes.secret)).data.secretKey
                if(turn!==generation.current)return
                setKey(secret)
            }else setKey('')
            setStatus(current)
            if(current.enabled&&['setup','confirm','regenerate'].includes(action)){
                const data=(await send<string[]|{recovery_codes:string[]}>(routes.codes)).data
                if(turn===generation.current)setCodes(Array.isArray(data)?data:data.recovery_codes)
            }
        }catch{
            if(turn===generation.current){clear();setError(true)}
        }finally{
            if(turn===generation.current)setBusy(false)
        }
    }

    return <Card className="two-factor" title={title} style={{marginTop:16,maxWidth:640}}>
        {error&&<Alert type="error" title={failed}/>}
        {!status?<Form form={form} layout="vertical" disabled={busy} onFinish={({password})=>perform('open',password)}>
            <Form.Item label={accountText.currentPassword} name="password" rules={[{required:true}]}><Input.Password autoComplete="current-password"/></Form.Item>
            <Button htmlType="submit" loading={busy}>{manage}</Button>
        </Form>:<Space orientation="vertical" style={{width:'100%'}}>
            <Typography.Text strong>{status.enabled?on:status.confirmation_required?pending:off}</Typography.Text>
            {key&&<><Typography.Text>{status.confirmation_required?instruction:enable}</Typography.Text><div><code style={{overflowWrap:'anywhere'}}>{key}</code></div></>}
            {key&&status.confirmation_required&&<Form form={form} layout="vertical" disabled={busy} onFinish={({code})=>perform('confirm',code)}>
                <Form.Item name="code" label={text.code} rules={[{required:true,whitespace:true}]}><Input autoComplete="one-time-code" inputMode="numeric"/></Form.Item>
                <Button htmlType="submit" type="primary" loading={busy}>{text.verify}</Button>
            </Form>}
            {codes.length>0&&<><Alert type="warning" title={save}/><ul>{codes.map((code,i)=><li key={i}><code>{code}</code></li>)}</ul></>}
            <Space wrap>
                {!status.enabled&&!key&&<Button type="primary" disabled={busy} onClick={()=>perform('setup')}>{status.confirmation_required?resume:enable}</Button>}
                {status.enabled&&!codes.length&&!key&&<Popconfirm title={warning} okText={reset} onConfirm={()=>perform('regenerate')}>
                    <Button disabled={busy}>{reset}</Button>
                </Popconfirm>}
                {(status.enabled||status.confirmation_required)&&!codes.length&&<Popconfirm title={warning} okText={disable} onConfirm={()=>perform('disable')}>
                    <Button danger disabled={busy}>{disable}</Button>
                </Popconfirm>}
                <Button onClick={clear}>{close}</Button>
            </Space>
        </Space>}
    </Card>
}
