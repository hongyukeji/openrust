// 把相同角色的另一位管理员分到编辑部。验证按当前任职查询历史活动，不能泄露本人的其他记录。
import assert from 'node:assert/strict'

export async function checkOverview(page,context,headers,origin){
    const api=origin+'/api/admin/v1/'
    for(const [kind,name] of [['departments','Editing'],['departments','Finance'],['positions','Editor']]){
        const r=await context.request.post(api+'organization/'+kind,{headers,data:{name}})
        assert.equal(r.status(),201)
    }
    assert.equal((await context.request.put(api+'organization/members/2/1/1',{headers,data:{}})).status(),204)
    const query=async(params,status=200)=>{
        const r=await context.request.get(api+'audit?'+params)
        assert.equal(r.status(),status)
        if(status===200)return (await r.json()).data.items
    }
    const editing='assignment=departments:1'
    const assigned=await query(editing)
    assert.ok(assigned.length>0&&assigned.every(r=>String(r.actor)==='2'))
    assert.deepEqual(await query(editing+'&actor=1'),[])
    assert.deepEqual(await query('assignment=departments:2'),[])
    assert.equal((await context.request.get(api+'me/activity?'+editing)).status(),422)
    await query('assignment=departments:999999',422)
    await query('created_from=99&created_before=99',422)
    const at=Math.floor(assigned[0].created_at/1000)
    assert.ok((await query(editing+'&created_from='+at+'&created_before='+(at+1))).some(r=>r.id===assigned[0].id))
    assert.ok(!(await query(editing+'&created_before='+at)).some(r=>r.id===assigned[0].id))
    const part=await query(editing+'&module=login')
    assert.ok(part.length>0&&part.every(r=>r.module==='login'))

    // 让其他账号的登录落到全站第二页，检查筛选在 SQL 分页前完成。
    for(let i=0;i<21;i++){
        const r=await context.request.post(api+'todos',{headers,data:{title:'Compare '+i,status:'pending',content:'',priority:'normal'}})
        assert.equal(r.status(),201)
    }
    await page.goto(origin+'/admin?locale=en&tab=page-W02')
    const panel=page.locator('.activity-widget')
    const reload=async (predicate,action)=>{
        const [response]=await Promise.all([
            page.waitForResponse(r=>{
                const url=new URL(r.url())
                return url.pathname==='/api/admin/v1/audit'&&predicate(url.searchParams)
            }),action()
        ])
        assert.equal(response.status(),200)
        return (await response.json()).data
    }
    const rows=panel.locator('.activity-group')
    await rows.first().waitFor()
    assert.ok((await panel.textContent()).includes(await page.evaluate(()=>Intl.DateTimeFormat().resolvedOptions().timeZone)))
    const older=await reload(q=>q.has('before'),()=>panel.getByText('Load more',{exact:true}).click())
    await panel.getByText('Latest records: '+(20+older.items.length)+' ·',{exact:false}).waitFor()
    const choose=async(name)=>{
        await panel.locator('.ant-select').click()
        await page.locator('.ant-select-item-option-content').filter({hasText:name}).first().click()
    }
    const filtered=await reload(q=>q.get('assignment')==='departments:1',()=>choose('Editing'))
    await panel.getByText('Source',{exact:true}).click()
    const signIn=rows.filter({hasText:'login'})
    await signIn.locator('button').click()
    assert.equal(await signIn.locator('p').count(),filtered.items.filter(r=>r.module==='login').length)
    await panel.getByText('Daily trend',{exact:true}).click()
    await rows.first().locator('button').click()
    assert.ok((await rows.first().locator('p').count())>0)
    const empty=panel.locator('.ant-empty')
    await reload(q=>q.has('created_before'),()=>panel.locator('input[type=date]').last().fill('2001-01-01'))
    await empty.waitFor()
    assert.equal(await rows.count(),0)
    await panel.locator('input[type=date]').first().fill('2002-01-01')
    await panel.locator('.ant-alert-warning').waitFor()
    await page.setViewportSize({width:390,height:850})
    await reload(q=>!q.has('created_before')&&!q.has('assignment'),()=>panel.getByText('Reset',{exact:true}).click())
    await rows.first().waitFor()
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    await page.setViewportSize({width:1280,height:850})
    console.log('日期边界、任职交集、来源与趋势下钻、空数据、窄屏重置通过')
}
