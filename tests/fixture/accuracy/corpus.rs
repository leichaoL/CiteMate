//! 虚构稿标注，正文和文末均从 1 开始计数。换行表示同一条目跨段。
//! 期望关系按标注条目的序号书写，评分时映射到原文位置。
use super::{Paper, Relation::*};

pub(super) const DEVELOPMENT: &[Paper] = &[
    Paper {
        name: "年在续行和无年份条目",
        body: &[
            "对照结果见（周乔，2018；陶然，2022）。",
            "郑衡（2019）提出不同假设。",
        ],
        entries: &[
            (
                "周乔，2018，《分组与估算》，《虚构学报》第2期。",
                "周乔:2018",
            ),
            (
                "陶然：《城乡比较》，《示例期刊》，\n2022年第3期，23–40页。",
                "陶然:2022",
            ),
            ("袁青：《地区访问录》，样例出版社。", "袁青:"),
            ("宋红：《样本补记》，示例出版社。", "宋红:"),
            (
                "郑衡，2019，《新方法》，《月刊》第6期。\n第41–53页。",
                "郑衡:2019",
            ),
        ],
        after: &["", "", "Abstract", "The study introduces a simple model."],
        citations: &[
            (1, "周乔，2018", "周乔:2018", Exact(1)),
            (1, "陶然，2022", "陶然:2022", Exact(2)),
            (2, "郑衡（2019）", "郑衡:2019", Exact(5)),
        ],
    },
    Paper {
        name: "标题年份、卷页、英文续段",
        body: &[
            "Chen (2023) examined variance.",
            "夏南（2024）讨论另一问题。",
        ],
        entries: &[
            (
                "Chen, H. (2023). Archives and data.\nFictional Review, 18(3), 214–226.",
                "chen:2023",
            ),
            (
                "夏南. 2018年调查结果再分析[J]. 示例期刊, 2024, 7(2): 5-9.",
                "夏南:2024",
            ),
        ],
        after: &["附录", "本页列出2019年的抽样说明。"],
        citations: &[
            (1, "Chen (2023)", "chen:2023", Exact(1)),
            (2, "夏南（2024）", "夏南:2024", Exact(2)),
        ],
    },
    Paper {
        name: "小写首字母、顺序、同姓",
        body: &[
            "First (Parker et al., 2021).",
            "Elsewhere (Bell et al., 2021).",
            "Also (Fox and Fox, 2020).",
            "See (Ford and Wells, 2017).",
        ],
        entries: &[
            (
                "Parker, j., Bell, R., and Lee, B. (2021). New data. Test Review, 3, 12–18.",
                "parker+bell+lee:2021",
            ),
            (
                "Fox, J., and Fox, B. (2020). A new series. Notes, 2, 4–12.",
                "fox+fox:2020",
            ),
            (
                "Ford, G., and R. Wells. (2017). Archives. Journal of Tests, 1, 6–9.",
                "ford+wells:2017",
            ),
        ],
        after: &[],
        citations: &[
            (1, "Parker et al., 2021", "parker:2021", Exact(1)),
            (2, "Bell et al., 2021", "bell:2021", Review(&[1])),
            (3, "Fox and Fox, 2020", "fox+fox:2020", Exact(2)),
            (4, "Ford and Wells, 2017", "ford+wells:2017", Exact(3)),
        ],
    },
    Paper {
        name: "文号、日期、样本期和真正的多年署名",
        body: &[
            "《通告》（研办发〔2016〕18号）及《意见》（研监发〔2020〕6号）。",
            "另见〔2018〕14号公告。示发〔2021〕21号要求说明口径。",
            "截至2020年3月，样本期（2019，2021），日期（2020，5，6）。",
            "调查期间为2018—2020年，Q1 2023. March 2021.",
            "叶明（2019，2021）分别讨论了两种情形。",
            "Hart (2017, 2022) examines the range.",
            "研究院（2016）公布了统计口径。",
        ],
        entries: &[
            ("叶明，2019，《年报》，《样例季刊》第1期。", "叶明:2019"),
            ("叶明，2021，《追访》，《样例季刊》第2期。", "叶明:2021"),
            (
                "Hart, H. (2017). Sampling. Example Notes, 3, 14–32.",
                "hart:2017",
            ),
            (
                "Hart, H. (2022). Revised model. Example Notes, 7, 5–12.",
                "hart:2022",
            ),
            ("研究院，2016，《统一统计》，样例出版社。", "研究院:2016"),
        ],
        after: &[],
        citations: &[
            (5, "叶明（2019，2021）", "叶明:2019", Exact(1)),
            (5, "叶明（2019，2021）", "叶明:2021", Exact(2)),
            (6, "Hart (2017, 2022)", "hart:2017", Exact(3)),
            (6, "Hart (2017, 2022)", "hart:2022", Exact(4)),
            (7, "研究院（2016）", "研究院:2016", Exact(5)),
        ],
    },
    Paper {
        name: "读者查漏页码",
        body: &[
            "许北（2018，9–12）说明了区别。",
            "Quinn (2021, 7-8) sets out the method.",
            "许北（2018：第9、16–18页）给出三例。",
            "Quinn (2021, pp. 6–9, 13, 27–30).",
            "许北〔2018：17–19〕。",
            "前文（许北，2018； moss et al., 2019, pp. 2–4 ; Quinn, 2021）。",
            "许北（2018，3－5月），许北（2018，5.5%）。",
            "May (2021, 5-6). 统计（2021，3），第一季（2021，1-3）。",
            "Quinn (2021, p. 4).",
        ],
        entries: &[
            ("许北，2018，《区分》，样例出版社。", "许北:2018"),
            (
                "Quinn, A. (2021). The method. Examples, 4(2), 1–40.",
                "quinn:2021",
            ),
            (
                "Moss, D., and Lowe, A. (2019). A model. Examples, 2, 1–11.",
                "moss+lowe:2019",
            ),
        ],
        after: &[],
        citations: &[
            (1, "许北（2018，9–12）", "许北:2018", Reader(1)),
            (2, "Quinn (2021, 7-8)", "quinn:2021", Reader(2)),
            (3, "许北（2018：第9、16–18页）", "许北:2018", Reader(1)),
            (
                4,
                "Quinn (2021, pp. 6–9, 13, 27–30)",
                "quinn:2021",
                Reader(2),
            ),
            (5, "许北〔2018：17–19〕", "许北:2018", Reader(1)),
            (6, "许北，2018", "许北:2018", Exact(1)),
            (6, "moss et al., 2019, pp. 2–4", "moss:2019", Reader(3)),
            (6, "Quinn, 2021", "quinn:2021", Exact(2)),
            (9, "Quinn (2021, p. 4)", "quinn:2021", Both(2)),
        ],
    },
    Paper {
        name: "方括号编号与图表",
        body: &[
            "结论见[1–3]。",
            "参见文献【2】、〔3〕。",
            "图【1】、表〔2〕、式【3】、第〔2〕章。",
            "样本【2018–2021】，公式〔1+2〕，附录【2】。",
            "见文献【2）及〔1】，还有范围【1–99999】。",
            "再见［1］。",
        ],
        entries: &[
            ("[1] 石田，2015，《日记》，样例出版社。", "#1"),
            ("[2] 余秋，2016，《访谈》，样例出版社。", "#2"),
            ("[3] 王真，2017，《笔记》，样例出版社。", "#3"),
        ],
        after: &[],
        citations: &[
            (1, "[1–3]", "#1", Exact(1)),
            (1, "[1–3]", "#2", Exact(2)),
            (1, "[1–3]", "#3", Exact(3)),
            (2, "【2】", "#2", Reader(2)),
            (2, "〔3〕", "#3", Reader(3)),
            (6, "［1］", "#1", Exact(1)),
        ],
    },
    Paper {
        name: "同年歧义、确实缺失、提示",
        body: &[
            "（程金等，2020；罗晴，2019；闵冬，2014）。",
            "另见（田夏，2019）。",
        ],
        entries: &[
            (
                "程金、姚峰，2020，《数据之源》，示例出版社。",
                "程金+姚峰:2020",
            ),
            (
                "程金、杨宜，2020，《模型之源》，示例出版社。",
                "程金+杨宜:2020",
            ),
            ("罗晴，2018，《复核方法》，示例出版社。", "罗晴:2018"),
            ("田夏，2019，《数据处理》，示例出版社。", "田夏:2019"),
        ],
        after: &[],
        citations: &[
            (1, "程金等，2020", "程金:2020", Review(&[1, 2])),
            (1, "罗晴，2019", "罗晴:2019", Review(&[3])),
            (1, "闵冬，2014", "闵冬:2014", Absent),
            (2, "田夏，2019", "田夏:2019", Exact(4)),
        ],
    },
    Paper {
        name: "机构简称与共同署名",
        body: &[
            "According to several reviews (RDC 2019; MRC and DPA 2020).",
            "See (ARC 2021).",
            "Wrong order (DPA and MRC 2020).",
            "No author (SCT 2022).",
        ],
        entries: &[
            (
                "Regional Data Council (RDC). 2019. An annual review.",
                "regionaldatacouncilrdc:2019",
            ),
            (
                "Model Review Council (MRC) and Data Planning Agency (DPA). 2020. Working paper.",
                "modelreviewcouncilmrc+dataplanningagencydpa:2020",
            ),
            (
                "Applied Research Committee (ARC). 2021. Models.",
                "appliedresearchcommitteearc:2021",
            ),
            (
                "Area Research Council (ARC). 2021. Survey.",
                "arearesearchcouncilarc:2021",
            ),
            (
                "Ward, T. (2022). Society and Community Trust (SCT).",
                "ward:2022",
            ),
        ],
        after: &[],
        citations: &[
            (1, "RDC 2019", "rdc:2019", Review(&[1])),
            (1, "MRC and DPA 2020", "mrc+dpa:2020", Review(&[2])),
            (2, "ARC 2021", "arc:2021", Review(&[3, 4])),
            (3, "DPA and MRC 2020", "dpa+mrc:2020", Absent),
            (4, "SCT 2022", "sct:2022", Absent),
        ],
    },
];

// 独立留出稿，阶段 2 各项规则调试期间不运行。
pub(super) const HOLDOUT: &[Paper] = &[
    Paper {
        name: "设备维护记录",
        body: &["维护频率已有研究（褚珊，2015；商文，2018）。", "石芬（2023）给出估计。"],
        entries: &[
            ("褚珊：《旧设备更新》，《设备月刊》，\n2015年第6期，第5–14页。", "褚珊:2015"),
            ("商文，2018，《运行效率》，《技术札记》第2期。\n第73–81页。", "商文:2018"),
            ("向秋：《术语目录》，示例出版社。", "向秋:"),
            ("石芬. 2016年设备调查[J]. 工业观察, 2023, 5(2): 3–9.", "石芬:2023"),
        ],
        after: &["附录一", "设备维护说明。"],
        citations: &[(1,"褚珊，2015","褚珊:2015", Exact(1)),(1,"商文，2018","商文:2018",Exact(2)),(2,"石芬（2023）","石芬:2023",Exact(4))],
    },
    Paper {
        name: "Ocean temperature",
        body: &["Previous work (Ortega et al., 1996; Klein and Ross, 2015).", "See also (Park, 2010)."],
        entries: &[
            ("Ortega, a., Foster, C., and Wolfe, T. (1996). Depth and temperature. Ocean Letters, 7, 14–26.", "ortega+foster+wolfe:1996"),
            ("Klein, L., and B. Ross. (2015). Surface zones. J. Marine Sci., 3, 72–80.", "klein+ross:2015"),
        ],
        after: &[],
        citations: &[(1,"Ortega et al., 1996","ortega:1996",Exact(1)),(1,"Klein and Ross, 2015","klein+ross:2015",Exact(2)),(2,"Park, 2010","park:2010",Absent)],
    },
    Paper {
        name: "农业生产",
        body: &[
            "参见农规〔2015〕37号、农办发〔2019〕5号。",
            "观察窗口为2016—2020年，样本期间（2015，2018）。",
            "丘野（2015，2018）用了两套指标。",
            "向蓝（2024，6-9）补充了新数据。",
            "增长率（2024，2.5%），数据截至2024年12月。",
        ],
        entries: &[
            ("丘野，2015，《产出》，《耕作学报》第3期。", "丘野:2015"),
            ("丘野，2018，《费用》，《耕作学报》第2期。", "丘野:2018"),
            ("向蓝，2024，《新指标》，《耕作学报》第1期。", "向蓝:2024"),
        ],
        after: &[],
        citations: &[(3,"丘野（2015，2018）","丘野:2015",Exact(1)),(3,"丘野（2015，2018）","丘野:2018",Exact(2)),(4,"向蓝（2024，6-9）","向蓝:2024",Reader(3))],
    },
    Paper {
        name: "Oral history",
        body: &[
            "Other accounts (Adler, 1997; brown et al., 2007, pp. 7–8; Craft, 2001).",
            "Craft (2001, pp. 4–7, 11) and Adler (1997, p. 5).",
            "May 2001. Q2 1997.",
        ],
        entries: &[
            ("Adler, J. (1997). Records. History, 5, 1–12.", "adler:1997"),
            ("Brown, C., and Walker, E. (2007). Interviews. History, 15, 1–20.", "brown+walker:2007"),
            ("Craft, P. (2001). Dialogue. Reviews, 9, 1–14.", "craft:2001"),
        ],
        after: &[],
        citations: &[
            (1,"Adler, 1997","adler:1997",Exact(1)), (1,"brown et al., 2007, pp. 7–8","brown:2007",Reader(2)),
            (1,"Craft, 2001","craft:2001",Exact(3)), (2, "Craft (2001, pp. 4–7, 11)","craft:2001",Reader(3)),
            (2,"Adler (1997, p. 5)","adler:1997",Both(1)),
        ],
    },
    Paper {
        name: "图像索引",
        body: &["比较[1,2]及文献〔1〕。", "图〔2〕与式【1】给出对照。", "表【2012–2015】显示了样本范围。"],
        entries: &[
            ("[1] 闵安. 图像检索[M]. 范例出版社, 2013.", "#1"),
            ("[2] 韩洁. 特征度量[M]. 范例出版社, 2015.", "#2"),
        ],
        after: &[],
        citations: &[(1,"[1,2]","#1",Exact(1)),(1,"[1,2]","#2",Exact(2)),(1,"〔1〕","#1",Reader(1))],
    },
    Paper {
        name: "Public transport",
        body: &["Funding (RTB 2011; PTC and UTP 2017).", "For the survey see (Hall, 2012).", "A separate claim (HST 2012)."],
        entries: &[
            ("Regional Transit Board (RTB). 2011. Funding systems.", "regionaltransitboardrtb:2011"),
            ("Public Transit Committee (PTC) and Urban Transport Panel (UTP). 2017. New routes.", "publictransitcommitteeptc+urbantransportpanelutp:2017"),
            ("Hall, S. (2012). High Speed Transit (HST). Mobility, 3, 21–24.", "hall:2012"),
        ],
        after: &[],
        citations: &[(1,"RTB 2011","rtb:2011",Review(&[1])),(1,"PTC and UTP 2017","ptc+utp:2017",Review(&[2])),(2,"Hall, 2012","hall:2012",Exact(3)),(3,"HST 2012","hst:2012",Absent)],
    },
];
