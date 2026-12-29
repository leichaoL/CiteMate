// 所有文稿和样式均作为数据传入，不拼入程序源码。
(function () {
    const data = JSON.parse(input);
    const CSL = module.exports;
    // APA 排序会重复展开同一宏。按名字缓存样式根上的查询，保留原节点。
    const find = CSL.XmlJSON.prototype.getNodesByName;
    const macros = new Map();
    CSL.XmlJSON.prototype.getNodesByName = function (node, tag, key, output) {
        if (node !== data.style || tag !== "macro" || !key || output) {
            return find.call(this, node, tag, key, output);
        }
        if (!macros.has(key)) macros.set(key, find.call(this, node, tag, key));
        return macros.get(key);
    };
    if (typeof compareChinese === "function" && /^zh\b/.test(data.style.attrs["default-locale"])) {
        CSL.stringCompare = compareChinese;
    }
    const records = {};
    const ids = data.items.map(item => {
        records[item.id] = item;
        return item.id;
    });
    const engine = new CSL.Engine({
        retrieveLocale: language => locales[language] || false,
        retrieveItem: id => records[id]
    }, data.style);
    // 引擎初始化时固定了默认语言的页码连接符，双语布局应按当前条目的语言取值。
    engine.fun.page_mangler = page => CSL.Util.PageRangeMangler.getFunction(engine, "page")(page);
    engine.setOutputFormat("html");
    engine.updateItems(ids);
    const result = engine.makeBibliography();
    if (!result) throw Error("样式未定义文末参考文献");
    return JSON.stringify(result[1].map((html, index) => ({
        ids: result[0].entry_ids[index],
        html: html.trim()
    })));
})()
