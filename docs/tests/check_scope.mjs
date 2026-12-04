import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {serve} from 'vitepress';
const require=createRequire(import.meta.url);
const {chromium}=require(process.env.DOCS_PLAYWRIGHT_MODULE || 'playwright');
const root=fileURLToPath(new URL('../',import.meta.url));
const paths=[...readFileSync(new URL('../en/README.md',import.meta.url),'utf8').matchAll(/\]\(([^)]+\.md)\)/g)].map(m=>m[1]);
const expectedSupportPages=new Set(paths.filter(file=>readFileSync(new URL('../en/'+file,import.meta.url),'utf8').includes('{#support-status}'))).size;
const browser=await chromium.launch({executablePath:process.env.DOCS_BROWSER_PATH});
try{
 for(const base of ['/','/docs/']){
  const {server}=await serve({root,base,port:0});
  try{
   const chapters = new Map();
   for(const language of ['en','zh-Hans','zh-Hant']){
    const page=await browser.newPage();const errors=[];page.on('pageerror',e=>errors.push(e.message));let count=0;
    for(const file of new Set(paths)){
     const url=`http://127.0.0.1:${server.address().port}${base}${language}/${file==='index.md'?'':file.replace(/\.md$/,'.html')}`;
     const response=await page.goto(url);assert.equal(response.status(),200,url);
     const article=page.locator('.vp-doc');assert((await article.innerText()).trim().length>80,`${url}: empty article`);
     const fragments = await article.evaluate(element => ({
         ids: [...element.querySelectorAll('[id]')].map(anchor => anchor.id),
         links: [...element.querySelectorAll('a[href]')].map(link => link.href),
     }));
     chapters.set(url, { ids: new Set(fragments.ids), links: fragments.links });
     if(await article.locator('#support-status').count()){
      for(const anchor of ['support-status','available-entry-points','scope']){
       assert.equal(await article.locator(`h2#${anchor}`).count(),1,`${url}: missing support section ${anchor}`);
      }
      assert(await article.locator('a[href*=".html"]').count()>0,`${url}: no native reference`);count++;
     }
    }
    assert.equal(count,expectedSupportPages,`${language}: unexpected support status coverage`);assert.deepEqual(errors,[]);
    console.log(`${base} ${language}: every navigation route rendered; ${count} explicit support pages PASS`);await page.close();
   }
   let checkedFragments = 0;
   for (const [source, { links }] of chapters) {
       for (const link of new Set(links)) {
           const destination = new URL(link);
           const fragment = destination.hash.slice(1);
           if (!fragment) continue;
           destination.hash = '';
           destination.search = '';
           const chapter = chapters.get(destination.href)
               ?? chapters.get(`${destination.href}.html`)
               ?? chapters.get(destination.href.replace(/\/index\.html$/, '/'));
           if (!chapter) continue;
           assert(chapter.ids.has(decodeURIComponent(fragment)), `${source}: missing chapter anchor ${link}`);
           checkedFragments++;
       }
   }
   console.log(`${base}: ${checkedFragments} links to navigation chapter anchors PASS`);
  }finally{await new Promise((resolve,reject)=>server.close(e=>e?reject(e):resolve()));}
 }
}finally{await browser.close();}
