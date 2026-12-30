/*
 * Copyright (c) 2019, Alliance for Open Media. All rights reserved.
 *
 * This source code is subject to the terms of the BSD 2 Clause License and
 * the Alliance for Open Media Patent License 1.0. If the BSD 2 Clause License
 * was not distributed with this source code in the LICENSE file, you can
 * obtain it at www.aomedia.org/license/software. If the Alliance for Open
 * Media Patent License 1.0 was not distributed with this source code in the
 * PATENTS file, you can obtain it at www.aomedia.org/license/patent.
 */

// Ported from upstream/aom/av1/encoder/mv_prec.c.

use crate::aom_ports::mem::CONVERT_TO_SHORTPTR;
use crate::av1::common::av1_common_int::{frame_is_intra_only, get_partition};
use crate::av1::common::av1_rtcd::av1_nn_predict;
use crate::av1::common::common_data::{block_size_high, block_size_wide};
use crate::av1::common::mvref_common::av1_ref_frame_type;
use crate::av1::common::tile_common::{av1_tile_set_col, av1_tile_set_row};
use crate::av1::encoder::encoder::get_mi_ext_idx;
use crate::av1::encoder::types::*;
use crate::types::*;

pub const NUM_LOGITS: i32 = 1;

static av1_mv_prec_mean: [f32; 18] = [
    143.67358891063745f32,
    141.6251917346238f32,
    0.36313633945679064f32,
    0.0028162791958822085f32,
    0.000484820537626698f32,
    0.002769969388939025f32,
    0.0f32,
    0.00031274626720947577f32,
    0.00020578555375160075f32,
    0.0007075246732697733f32,
    0.000539641029909925f32,
    0.0013939401375906984f32,
    4.985394760423499f32,
    4.985394760423499f32,
    4.9992148717283085f32,
    5.143739822380163f32,
    5.518483124004564f32,
    87.63597847427077f32,
];

static av1_mv_prec_std: [f32; 18] = [
    66.86256140247244f32,
    68.04472572607503f32,
    13.23247674430399f32,
    0.0029123438396921955f32,
    0.0015331406169374737f32,
    0.0029149813096313775f32,
    1.0f32,
    0.00047501102871357813f32,
    0.00030025962993117947f32,
    0.0009861163580391207f32,
    0.0012157593528004055f32,
    0.002004954948490521f32,
    6.539447500484038f32,
    6.539447500484038f32,
    6.396589058279465f32,
    3.4870155874262516f32,
    3.8911353973740535f32,
    112.07985259573601f32,
];

static av1_mv_prec_nn_weights_layer_0: [f32; 576] = [
    -0.13008492159557145f32,
    -0.1483527373474774f32,
    0.08112076098858864f32,
    -0.9582568679627453f32,
    -0.34794757171071206f32,
    0.6465225723304947f32,
    0.0f32,
    0.06754171885839604f32,
    0.27156803620541214f32,
    0.10635231245664407f32,
    -0.031183926995968583f32,
    0.048122572260291f32,
    -0.19498534230045128f32,
    -0.2614116319273316f32,
    -0.3223762845136331f32,
    -1.2063368350609205f32,
    -0.523333556911706f32,
    1.075632260890728f32,
    0.48989726814387946f32,
    -0.34816466111070477f32,
    0.41668357610256473f32,
    -1.0973562848791671f32,
    0.04183921854389494f32,
    -0.9123815389260476f32,
    0.0f32,
    0.859965047744027f32,
    0.1962095804679813f32,
    0.2606564339077058f32,
    0.26695868715184895f32,
    0.5319308568326692f32,
    -0.23717505799723165f32,
    -0.43127224481782567f32,
    -0.3214545776203726f32,
    0.5850852241402176f32,
    -0.26705531612587813f32,
    -0.5786016766610093f32,
    0.9360519909983003f32,
    0.20771329289016555f32,
    -0.027614159544811823f32,
    -1.175022807046164f32,
    -0.07578967497693835f32,
    0.6890172485324256f32,
    0.0f32,
    -0.008008338164988263f32,
    -0.08064800010158935f32,
    -0.22606910981666667f32,
    0.4541586669210879f32,
    0.07731527661370792f32,
    -0.6744475941247964f32,
    -0.2625842448396184f32,
    1.7018613444303785f32,
    -0.08622229073162656f32,
    0.041858142814941275f32,
    -0.24575964090386415f32,
    -0.046626044730994964f32,
    0.7608713064175202f32,
    -0.23330119070907146f32,
    -0.10115510984500826f32,
    0.9722537349192069f32,
    0.11718554254290829f32,
    0.0f32,
    0.2075123446014759f32,
    0.09465167310768637f32,
    0.7609896851963016f32,
    0.4441038581385328f32,
    0.26064144727430955f32,
    -0.14678625366485035f32,
    -0.03597014452200524f32,
    0.3128680867196166f32,
    1.102496797385966f32,
    0.06642253233084111f32,
    -1.2665494483407629f32,
    0.09049412632000911f32,
    -1.1160621999565095f32,
    0.043420275255913035f32,
    -0.8811412259978966f32,
    0.21076234632287777f32,
    0.16571534463543866f32,
    0.0f32,
    -0.7324075176473275f32,
    -0.3677622514459495f32,
    0.3273532243056415f32,
    0.22922161936797775f32,
    0.8204766691058087f32,
    0.02982161033720488f32,
    0.5266419954188112f32,
    -1.0032154963302191f32,
    0.7007602969763729f32,
    0.37196355167990885f32,
    -0.7608579453228548f32,
    0.08568111584781847f32,
    0.07011061059123677f32,
    0.3233263598082507f32,
    -0.08249928295410253f32,
    0.08220165761319252f32,
    0.22148722752246794f32,
    0.0f32,
    0.6122392701743506f32,
    -0.26429838296378333f32,
    0.31958081620005463f32,
    -0.006027177397853826f32,
    -0.3088310785887994f32,
    -0.5436192046707807f32,
    -0.011080356757423306f32,
    0.12632650770008413f32,
    -0.45097913215234525f32,
    1.8008072867127298f32,
    -0.7630029654575501f32,
    -0.4054774329826579f32,
    0.40386074452544535f32,
    -0.18541426257453025f32,
    0.2444879765079863f32,
    -0.6216724756115081f32,
    0.27030299321302f32,
    0.0f32,
    -0.6835848952967989f32,
    -0.7914184320964815f32,
    -0.6761595019582928f32,
    -1.009565565604081f32,
    -0.1904242439353305f32,
    0.4463417126318631f32,
    0.6025503823452971f32,
    0.5149990860115566f32,
    1.0242970663937634f32,
    0.037947306826401385f32,
    0.07039339786212848f32,
    0.14273796789711987f32,
    0.168103961425691f32,
    1.6596066376811978f32,
    0.19321092229384657f32,
    -0.3710750388148514f32,
    -0.01717015559410288f32,
    0.0f32,
    0.3005688477942597f32,
    0.23877080653829577f32,
    0.2718594552971173f32,
    0.3885402571589898f32,
    0.32999531945669247f32,
    -0.6134460954213243f32,
    -0.13972265462799183f32,
    -0.07180089575716991f32,
    -1.014572598188105f32,
    0.0717207322809836f32,
    0.34896157745155615f32,
    -0.27127687591403f32,
    -0.5058651212773623f32,
    -1.5442435628306925f32,
    -0.6399784724734707f32,
    0.6274301429074947f32,
    -0.4645750072767051f32,
    0.0f32,
    -0.2406726815244178f32,
    -0.06321214115916597f32,
    0.312856714253404f32,
    0.16459514124116134f32,
    0.3993579604809623f32,
    -0.15232044351561913f32,
    -0.5613743948568469f32,
    0.7219801372223262f32,
    0.2936857469624009f32,
    0.7823466656034087f32,
    -0.12416947814098349f32,
    -0.36413756654028345f32,
    -0.07992098796866462f32,
    -0.7395722879842416f32,
    0.8639913543220514f32,
    -0.311931773757945f32,
    -1.7308240470400613f32,
    0.0f32,
    0.394499716712104f32,
    0.6511462819539963f32,
    -0.0722425275974144f32,
    0.13490818194661386f32,
    0.055319135836378035f32,
    0.15389577508097013f32,
    0.28958598328870605f32,
    -0.14608429470539772f32,
    0.09488817462478298f32,
    -0.17231294096622088f32,
    0.6721115415911466f32,
    -0.05664621150536103f32,
    0.03291799673669331f32,
    0.02845382711057482f32,
    -0.9953563446999164f32,
    -0.17994298220605923f32,
    0.6560824519337476f32,
    0.0f32,
    -0.30990646375917935f32,
    0.17215517202874f32,
    0.2026816225170481f32,
    0.22011958747715601f32,
    0.3562520768889686f32,
    -0.18436559057189175f32,
    0.1733377147302066f32,
    0.02818276995640877f32,
    -0.29703005574859076f32,
    -0.3310652639215064f32,
    -1.6091173258529277f32,
    0.45461585790028003f32,
    -0.5078643334592593f32,
    -0.338997374732338f32,
    0.4688619590359733f32,
    0.627099126828289f32,
    -0.5249801376494249f32,
    0.0f32,
    0.34465498218272883f32,
    0.009891680630908135f32,
    -0.27244020967349f32,
    0.05404589867626979f32,
    -0.06220329325739666f32,
    -0.13365376464759104f32,
    -0.13098573553512366f32,
    0.11434198976289106f32,
    0.6740951247574676f32,
    1.3381727185724581f32,
    -1.4865773213251936f32,
    0.05809898701966341f32,
    0.25380780261023456f32,
    1.2716367496512722f32,
    0.1768290070780598f32,
    -0.07554828135356352f32,
    0.8180570085344856f32,
    0.0f32,
    1.0788448980077463f32,
    0.0651938742459459f32,
    0.3807672030015587f32,
    0.6144792680268445f32,
    0.011660612214908059f32,
    -0.018306023765580288f32,
    0.44140813809926516f32,
    -0.13411994195502386f32,
    0.15920368955127778f32,
    -0.19382358417849888f32,
    -0.08802147969690055f32,
    -0.019731052733814477f32,
    0.1104744229169665f32,
    -0.195834419735958f32,
    -0.5005295046454347f32,
    -0.17041241868229032f32,
    -0.471942117351489f32,
    0.0f32,
    -0.3599073304761372f32,
    -0.2745532782968519f32,
    -0.8323064841106417f32,
    -0.88355885384943f32,
    -0.02826466859020679f32,
    0.06977870308805256f32,
    0.11926112095374196f32,
    1.367382707959643f32,
    -0.06119843162964051f32,
    -0.5331395268889569f32,
    -1.2155531584240624f32,
    -0.01896651779524327f32,
    0.10591845408571081f32,
    -0.010632842156504733f32,
    0.6150787968629282f32,
    -0.4191690185896091f32,
    -0.9961718918346271f32,
    0.0f32,
    0.23370364516013867f32,
    0.4156033072362998f32,
    0.1261005546633433f32,
    0.0812413884532226f32,
    -0.008894337353937203f32,
    0.07984447025056046f32,
    -0.1258098052766725f32,
    -0.40245475467767916f32,
    1.78188906675019f32,
    -1.1544387954232302f32,
    -0.41768781481273387f32,
    0.6791211165341995f32,
    -0.4175127856183446f32,
    -0.07353219159767788f32,
    -0.2888813577574072f32,
    -0.7107767892597061f32,
    -1.0450031091195449f32,
    0.0f32,
    -0.9221599545079143f32,
    -0.6747876356740621f32,
    0.30241454354872105f32,
    0.4924965303373908f32,
    -0.14042722740054084f32,
    0.27744210409350445f32,
    -0.14788270997426836f32,
    -0.9081467469237995f32,
    -0.04513115674995093f32,
    -0.5254168669125793f32,
    -0.6999012037974789f32,
    0.434661246306547f32,
    -0.7193303957246092f32,
    -0.9117952623409744f32,
    -1.5097267865916142f32,
    -0.20779888103770922f32,
    0.4935562480901218f32,
    0.0f32,
    0.18303393908923593f32,
    0.34753722677570037f32,
    0.29291001533177663f32,
    0.3832351878354224f32,
    0.3295194956120599f32,
    -0.32398033003617527f32,
    -0.31570906736433746f32,
    0.23657779050372962f32,
    0.9510794465234161f32,
    -0.5122243902568278f32,
    0.08652112725315658f32,
    0.2246634353717998f32,
    -0.9032595595582497f32,
    -0.8936484034533545f32,
    0.6012969720865752f32,
    -0.6454216646117924f32,
    -1.1753786049658332f32,
    0.0f32,
    -0.4360545677728656f32,
    -0.6586237455328507f32,
    -0.34347301697886656f32,
    -0.8909724651992144f32,
    -0.24378721818350263f32,
    0.6179733359297576f32,
    0.0661661181742234f32,
    -0.14120142044993794f32,
    -0.07732699885498932f32,
    1.0221355882357506f32,
    0.44514798994115284f32,
    -0.7371569579959046f32,
    -0.7212499572378936f32,
    0.7453626921081045f32,
    0.5478757761345768f32,
    -0.39411232789985384f32,
    0.7200542656743857f32,
    0.0f32,
    -0.11790869453118827f32,
    -0.12317030713581928f32,
    -0.4207902738133338f32,
    0.15895105878327986f32,
    0.304261777102111f32,
    0.11450744587017621f32,
    -0.11470709991317944f32,
    0.5949222371739038f32,
    0.6549518619412444f32,
    -0.24390606570422838f32,
    -0.4212796009440803f32,
    -0.6269666206320964f32,
    -0.5421193969807078f32,
    -0.12297772128652287f32,
    0.021517257619930424f32,
    0.25462855095544523f32,
    -0.22107798187348246f32,
    0.0f32,
    0.5204516300095662f32,
    0.2837402841862462f32,
    0.11310823283285916f32,
    0.8944351685018025f32,
    0.17487203235834015f32,
    -0.5271221928634433f32,
    -0.19516594503423199f32,
    0.452456617580365f32,
    1.2456272242706414f32,
    0.24166615894862817f32,
    0.09411429305204502f32,
    -0.2730072283327243f32,
    -0.8129383770918172f32,
    -0.24093254193486136f32,
    0.5696499174142177f32,
    -0.11110805836073044f32,
    -0.3968204166235694f32,
    0.0f32,
    -0.04388165369378549f32,
    -0.005631266017272595f32,
    -0.02574211858479705f32,
    0.06230399626660669f32,
    0.17677671232932785f32,
    0.5172871274400965f32,
    0.4919150085620063f32,
    -1.597656637582941f32,
    0.02415185715719143f32,
    -0.17945446376668306f32,
    -0.39340600199798886f32,
    0.25013205256886845f32,
    0.05972330340308685f32,
    0.1359911505596489f32,
    -0.02341033271820833f32,
    0.15726074644063684f32,
    0.47512625913020357f32,
    0.0f32,
    0.7327341664835779f32,
    -0.3689092312320013f32,
    0.4571824787436036f32,
    0.6215465537945456f32,
    0.0944111296842023f32,
    -0.12571956176607574f32,
    -0.2507235674395462f32,
    -0.09579602654351593f32,
    1.4463357293728496f32,
    0.749153535856049f32,
    -0.5553955120807588f32,
    -0.09622771929369946f32,
    -0.2598697420394813f32,
    -0.964691815299676f32,
    -0.8289963178173902f32,
    0.7112949291983329f32,
    -0.8667009730492162f32,
    0.0f32,
    -0.48698304169042794f32,
    -0.18786095669893707f32,
    -0.11425249263203247f32,
    -0.3693391011684809f32,
    0.09933145842585253f32,
    0.2568559685298844f32,
    0.7048512233651738f32,
    0.6056238412407038f32,
    -0.4355558119826642f32,
    0.17318931883915484f32,
    0.6481333496429564f32,
    -0.45728823054344486f32,
    -0.006325004538589701f32,
    0.45609864075494927f32,
    -0.6199385981116988f32,
    0.035105808783046165f32,
    0.1203147963894839f32,
    0.0f32,
    0.383402190836527f32,
    0.048429009055370106f32,
    0.5887186439275204f32,
    -0.20538767641607814f32,
    -0.031237879611002117f32,
    0.3140759860883231f32,
    0.24447070584999556f32,
    0.7271263905705878f32,
    0.8432799162434237f32,
    -0.11530577554199217f32,
    -0.7781023892314718f32,
    0.05359488822710336f32,
    0.5624870388700809f32,
    0.5134656523208906f32,
    0.18304041423438375f32,
    -0.04237421156328257f32,
    -0.20759809886942207f32,
    0.0f32,
    -0.06249337454975615f32,
    0.10081284533873777f32,
    0.3894374350259183f32,
    1.518217777528342f32,
    -0.9100037950171563f32,
    0.17796906121831477f32,
    -0.2892167255357892f32,
    0.6117902467884032f32,
    0.13332120964959573f32,
    -0.3487155932849374f32,
    -0.32920583745734694f32,
    0.08242631209809854f32,
    -0.24920225708110588f32,
    0.8401757259392635f32,
    0.11729108681358365f32,
    0.11222925752499184f32,
    -0.027078490721459958f32,
    0.0f32,
    0.726132375517389f32,
    0.72220359881096f32,
    0.5721582611845177f32,
    0.15139162075524315f32,
    0.6676549461551197f32,
    -0.321449586554697f32,
    -0.10141104515219895f32,
    -0.09711123988777906f32,
    0.9623356184776928f32,
    -0.7941822373167173f32,
    -0.9373923554119346f32,
    0.4573241832354059f32,
    -0.42029139056126147f32,
    0.2675223459380999f32,
    -0.5487300191551386f32,
    0.2236621891916084f32,
    0.11692039230044018f32,
    0.0f32,
    0.1758399202780961f32,
    0.676447587678781f32,
    0.5945412815881029f32,
    0.5669863357359594f32,
    0.8433565415303922f32,
    -0.30300550790708036f32,
    -0.43332881999693673f32,
    -0.4996522695731392f32,
    -0.2084930815451962f32,
    0.27765278702463786f32,
    1.0886848763946915f32,
    -0.0739433655813831f32,
    -0.4762801579229192f32,
    -0.2490825339320731f32,
    -1.8820479350439439f32,
    -0.4251592225775914f32,
    -0.3992922365484464f32,
    0.0f32,
    0.19598917760218867f32,
    0.4860238022746914f32,
    0.3364528828641281f32,
    0.3350950865226741f32,
    0.2773654548632006f32,
    -0.30547262140782566f32,
    0.028649620490728344f32,
    -0.11763407628280315f32,
    0.6237318502627169f32,
    -0.3958952632477945f32,
    0.14797171297835243f32,
    0.45821729624747465f32,
    -0.8687137170773626f32,
    0.06989667196937126f32,
    -0.5752606929478727f32,
    0.16986945686358412f32,
    0.6925071596817824f32,
    0.0f32,
    0.4991250796183003f32,
    0.03424654896322111f32,
    0.6153698611882319f32,
    0.5070872444849457f32,
    0.43615747516328135f32,
    -0.7870352838659244f32,
    -0.6424101231965247f32,
    -0.7005774876651399f32,
    0.79983115431488f32,
    0.15720357955596242f32,
    -1.408372612176309f32,
    -0.039294695217213765f32,
    0.6979415372962309f32,
    0.27403316751965656f32,
    1.2844596102619275f32,
    -0.2781534150257364f32,
    0.3248437714908865f32,
    0.0f32,
    0.4364362371752831f32,
    -0.2548580911485434f32,
    -0.19578001373349452f32,
    -0.04597194387828005f32,
    -0.010035156855533233f32,
    0.0415941475251266f32,
    0.07929549739797387f32,
    -0.060629652912508866f32,
    0.5977303008711333f32,
    -1.4404008068066554f32,
    0.8555694790197376f32,
    -0.03693438534401856f32,
    0.17761411164512408f32,
    -0.11858304304109235f32,
    -1.4241324353471327f32,
    0.1533849765389186f32,
    0.7650643783126995f32,
    0.0f32,
    -0.0639949379280401f32,
    0.4288617817939563f32,
    0.4235508646885404f32,
    0.3419843254383798f32,
    -0.015992360660098768f32,
    -0.773247697505441f32,
    -0.4908452922015917f32,
    0.9868134897291486f32,
    -0.5078689994742608f32,
    1.05632043744864f32,
    -0.38867419409275117f32,
    -0.0065547696858664194f32,
    -0.3056003173415037f32,
    -0.333762331930102f32,
    0.4459671174011671f32,
    0.08219092584580244f32,
    -0.08099158579518179f32,
    0.0f32,
    -0.1568180656346373f32,
    -0.061962372393910135f32,
    0.14065868174859464f32,
    -0.055925712798972765f32,
    0.05136117465820622f32,
    0.0907831030477633f32,
    0.19518110495319604f32,
    -0.7470794578145956f32,
    1.5945999734733545f32,
    -0.4351697502345834f32,
    -0.33253649399571805f32,
];

static av1_mv_prec_nn_bias_layer_0: [f32; 32] = [
    -0.651213833993862f32,
    -1.1243309933417809f32,
    -0.2123880023097051f32,
    0.23095477452877616f32,
    -0.6668057665893545f32,
    0.3082268148379634f32,
    -0.3344916753975844f32,
    -0.20920185606857844f32,
    0.6057933917964854f32,
    0.5031857662559803f32,
    -1.5380096313468152f32,
    -0.4457245344804041f32,
    1.82368055812373f32,
    0.7973912064077963f32,
    0.25706500555622913f32,
    0.1394695119825382f32,
    0.4508811973450553f32,
    -0.5408959545111782f32,
    1.064829233697863f32,
    0.3733268644246235f32,
    1.1173169029905483f32,
    -0.2012817466400134f32,
    -0.16628447748302294f32,
    1.3086000088940826f32,
    0.7267092979664235f32,
    -0.9097857006590555f32,
    -0.7564259343863077f32,
    -0.49844128036716173f32,
    -0.4675729246975423f32,
    -0.03626154526362181f32,
    -0.41957330902404616f32,
    -0.9658160514319954f32,
];

static av1_mv_prec_nn_weights_layer_1: [f32; 32] = [
    1.5017296484510276f32,
    1.044216918060133f32,
    -1.066541411740906f32,
    -0.7762965171172661f32,
    -0.9814396609661653f32,
    0.9334065847340715f32,
    0.7117244268817873f32,
    -0.7695942296628597f32,
    0.7892157680137047f32,
    -0.5786309358654476f32,
    -2.4444494892027264f32,
    1.1666759262637185f32,
    -0.9699580532370483f32,
    0.5849682956422552f32,
    -1.0372272986941953f32,
    -0.5005014627824439f32,
    1.1816204711740521f32,
    -1.2204867615892114f32,
    0.4510263977504913f32,
    0.35567865078585165f32,
    -0.7811389330738839f32,
    -0.6643977800301099f32,
    -0.6283287371705794f32,
    0.790873821018048f32,
    0.8861643352684585f32,
    0.6438840651522237f32,
    0.6677191546466089f32,
    0.9703715021995785f32,
    1.250893534236489f32,
    0.7733742028067933f32,
    -1.249673977776904f32,
    -1.2890127265725608f32,
];

static av1_mv_prec_nn_bias_layer_1: [f32; 1] = [-0.341771735378258f32];

#[repr(transparent)]
struct SyncNnConfig(NN_CONFIG);

// SAFETY: `SyncNnConfig` wraps an immutable `NN_CONFIG` whose weight and bias
// pointers refer exclusively to `'static` read-only float arrays and are never mutated.
unsafe impl Sync for SyncNnConfig {}

static AV1_MV_PREC_DNN_CONFIG: SyncNnConfig = SyncNnConfig(NN_CONFIG {
    num_inputs: NUM_DNN_FEATURES,
    num_outputs: NUM_LOGITS,
    num_hidden_layers: NUM_DNN_LAYERS,
    num_hidden_nodes: [MV_PREC_LAYER_SIZE_0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    weights: [
        av1_mv_prec_nn_weights_layer_0.as_ptr(),
        av1_mv_prec_nn_weights_layer_1.as_ptr(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
    ],
    bias: [
        av1_mv_prec_nn_bias_layer_0.as_ptr(),
        av1_mv_prec_nn_bias_layer_1.as_ptr(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
        ::core::ptr::null(),
    ],
});

#[forbid(unsafe_code)]
mod core {
    use super::{av1_mv_prec_mean, av1_mv_prec_std};
    use crate::aom_dsp::prob::update_cdf_slice;
    use crate::av1::common::blockd::get_partition_subsize;
    use crate::av1::common::common_data::mi_size_wide;
    use crate::av1::encoder::cost::av1_cost_symbol;
    use crate::av1::encoder::encodemv::{mv_class_and_offset, mv_joint};
    use crate::av1::encoder::types::*;
    use crate::platform::c_assert;
    use crate::types::*;

    #[inline]
    pub(super) fn frame_allows_smart_mv(is_intra_only: bool, gf_update_type: i32) -> i32 {
        i32::from(
            !is_intra_only
                && !(gf_update_type == INTNL_OVERLAY_UPDATE as i32
                    || gf_update_type == OVERLAY_UPDATE as i32),
        )
    }

    #[derive(Copy, Clone)]
    pub(super) struct CandMv {
        pub this_mv: MV,
        pub comp_mv: MV,
    }

    #[inline]
    pub(super) fn get_ref_mv_for_mv_stats(
        mode: PREDICTION_MODE,
        mut ref_mv_idx: i32,
        is_compound: bool,
        ref_frame_type: usize,
        ref_mv_count: u8,
        ref_mv_stack: &[CandMv],
        global_mv: MV,
        ref_idx: i32,
    ) -> MV {
        if i32::from(mode) == NEAR_NEWMV as i32 || i32::from(mode) == NEW_NEARMV as i32 {
            c_assert!(
                is_compound,
                c"has_second_ref(mbmi)",
                c"upstream/aom/av1/encoder/mv_prec.c",
                26,
                c"get_ref_mv_for_mv_stats"
            );
            ref_mv_idx += 1;
        }
        let _ = ref_frame_type;
        if is_compound {
            c_assert!(
                ref_idx == 0 || ref_idx == 1,
                c"ref_idx == 0 || ref_idx == 1",
                c"upstream/aom/av1/encoder/mv_prec.c",
                35,
                c"get_ref_mv_for_mv_stats"
            );
            let cand = ref_mv_stack[ref_mv_idx as usize];
            return if ref_idx != 0 {
                cand.comp_mv
            } else {
                cand.this_mv
            };
        }
        c_assert!(
            ref_idx == 0,
            c"ref_idx == 0",
            c"upstream/aom/av1/encoder/mv_prec.c",
            40,
            c"get_ref_mv_for_mv_stats"
        );
        if ref_mv_idx < i32::from(ref_mv_count) {
            ref_mv_stack[ref_mv_idx as usize].this_mv
        } else {
            global_mv
        }
    }

    #[inline]
    pub(super) fn get_symbol_cost(cdf: &[aom_cdf_prob], symbol: usize) -> i32 {
        let cur_cdf = (CDF_PROB_TOP - i32::from(cdf[symbol])) as aom_cdf_prob;
        let prev_cdf = if symbol != 0 {
            (CDF_PROB_TOP - i32::from(cdf[symbol - 1])) as aom_cdf_prob
        } else {
            0
        };
        let diff = i32::from(cur_cdf) - i32::from(prev_cdf);
        let p15 = diff.max(4) as aom_cdf_prob;
        av1_cost_symbol(p15)
    }

    fn keep_one_comp_stat(
        mv_stats: &mut MV_STATS,
        comp_val: i32,
        cur_mvcomp_ctx: &mut nmv_component,
        use_hp: bool,
        rates: &mut [i32; 5],
    ) -> i32 {
        c_assert!(
            comp_val != 0,
            c"comp_val != 0 && \"mv component should not have zero value!\"",
            c"upstream/aom/av1/encoder/mv_prec.c",
            57,
            c"keep_one_comp_stat"
        );
        let sign = i32::from(comp_val < 0);
        let mag = if sign != 0 { -comp_val } else { comp_val };
        let (mv_class_u8, offset) = mv_class_and_offset(mag - 1);
        let mv_class = i32::from(mv_class_u8);
        let int_part = offset >> 3;
        let frac_part = (offset >> 1) & 3;
        let high_part = offset & 1;

        let sign_rate = get_symbol_cost(&cur_mvcomp_ctx.sign_cdf, sign as usize);
        rates[0] = sign_rate;
        update_cdf_slice(&mut cur_mvcomp_ctx.sign_cdf, sign as i8, 2);

        let class_rate = get_symbol_cost(&cur_mvcomp_ctx.classes_cdf, mv_class as usize);
        rates[1] = class_rate;
        update_cdf_slice(
            &mut cur_mvcomp_ctx.classes_cdf,
            mv_class as i8,
            MV_CLASSES as usize,
        );

        let mut int_bit_rate = 0;
        if mv_class == MV_CLASS_0 as i32 {
            int_bit_rate = get_symbol_cost(&cur_mvcomp_ctx.class0_cdf, int_part as usize);
            update_cdf_slice(
                &mut cur_mvcomp_ctx.class0_cdf,
                int_part as i8,
                CLASS0_SIZE as usize,
            );
        } else {
            let n = (mv_class + CLASS0_BITS - 1) as usize;
            for i in 0..n {
                let bit = (int_part >> i) & 1;
                int_bit_rate += get_symbol_cost(&cur_mvcomp_ctx.bits_cdf[i], bit as usize);
                update_cdf_slice(&mut cur_mvcomp_ctx.bits_cdf[i], bit as i8, 2);
            }
        }
        rates[2] = int_bit_rate;

        let frac_cdf = if mv_class != 0 {
            &mut cur_mvcomp_ctx.fp_cdf
        } else {
            &mut cur_mvcomp_ctx.class0_fp_cdf[int_part as usize]
        };
        let frac_part_rate = get_symbol_cost(frac_cdf, frac_part as usize);
        rates[3] = frac_part_rate;
        update_cdf_slice(frac_cdf, frac_part as i8, MV_FP_SIZE as usize);

        let high_cdf = if mv_class != 0 {
            &mut cur_mvcomp_ctx.hp_cdf
        } else {
            &mut cur_mvcomp_ctx.class0_hp_cdf
        };
        let high_part_rate = if use_hp {
            let rate = get_symbol_cost(high_cdf, high_part as usize);
            update_cdf_slice(high_cdf, high_part as i8, 2);
            rate
        } else {
            0
        };
        rates[4] = high_part_rate;

        mv_stats.last_bit_zero += i32::from(high_part == 0);
        mv_stats.last_bit_nonzero += high_part;
        sign_rate + class_rate + int_bit_rate + frac_part_rate + high_part_rate
    }

    pub(super) fn keep_one_mv_stat(
        mv_stats: &mut MV_STATS,
        ref_mv: MV,
        cur_mv: MV,
        nmvc: &mut nmv_context,
        use_hp: bool,
    ) {
        let diff = MV {
            row: (i32::from(cur_mv.row) - i32::from(ref_mv.row)) as i16,
            col: (i32::from(cur_mv.col) - i32::from(ref_mv.col)) as i16,
        };
        let mv_joint_val = i32::from(mv_joint(diff));
        let hp_diff = diff;
        let hp_mv_joint = i32::from(mv_joint(hp_diff));
        let truncated_diff = MV {
            row: (i32::from(diff.row) / 2 * 2) as i16,
            col: (i32::from(diff.col) / 2 * 2) as i16,
        };
        let lp_diff = if use_hp { truncated_diff } else { diff };
        let lp_mv_joint = i32::from(mv_joint(lp_diff));

        let mv_joint_rate = get_symbol_cost(&nmvc.joints_cdf, mv_joint_val as usize);
        let hp_mv_joint_rate = get_symbol_cost(&nmvc.joints_cdf, hp_mv_joint as usize);
        let lp_mv_joint_rate = get_symbol_cost(&nmvc.joints_cdf, lp_mv_joint as usize);
        update_cdf_slice(&mut nmvc.joints_cdf, mv_joint_val as i8, MV_JOINTS as usize);

        mv_stats.total_mv_rate += mv_joint_rate;
        mv_stats.hp_total_mv_rate += hp_mv_joint_rate;
        mv_stats.lp_total_mv_rate += lp_mv_joint_rate;
        mv_stats.mv_joint_count[mv_joint_val as usize] += 1;

        for comp_idx in 0..2usize {
            let (comp_val, hp_comp_val, lp_comp_val) = if comp_idx != 0 {
                (
                    i32::from(diff.col),
                    i32::from(hp_diff.col),
                    i32::from(lp_diff.col),
                )
            } else {
                (
                    i32::from(diff.row),
                    i32::from(hp_diff.row),
                    i32::from(lp_diff.row),
                )
            };
            let mut rates = [0_i32; 5];
            let comp_rate = if comp_val != 0 {
                keep_one_comp_stat(
                    mv_stats,
                    comp_val,
                    &mut nmvc.comps[comp_idx],
                    use_hp,
                    &mut rates,
                )
            } else {
                0
            };
            let hp_rate = if hp_comp_val != 0 {
                rates[0] + rates[1] + rates[2] + rates[3] + rates[4]
            } else {
                0
            };
            let lp_rate = if lp_comp_val != 0 {
                rates[0] + rates[1] + rates[2] + rates[3]
            } else {
                0
            };
            mv_stats.total_mv_rate += comp_rate;
            mv_stats.hp_total_mv_rate += hp_rate;
            mv_stats.lp_total_mv_rate += lp_rate;
        }
    }

    pub(super) fn collect_block_mv_stats(
        mv_stats: &mut MV_STATS,
        nmvc: &mut nmv_context,
        use_hp: bool,
        mode: PREDICTION_MODE,
        ref_mv_idx: i32,
        is_compound: bool,
        ref_frame_type: usize,
        block_mvs: [MV; 2],
        ref_mv_count: u8,
        ref_mv_stack: &[CandMv],
        global_mv: MV,
    ) {
        mv_stats.inter_count += 1;
        let comp_i = i32::from(is_compound);
        let mode_i = i32::from(mode);
        if mode_i == NEWMV as i32 || mode_i == NEW_NEWMV as i32 {
            for ref_idx in 0..(1 + comp_i) {
                let ref_mv = get_ref_mv_for_mv_stats(
                    mode,
                    ref_mv_idx,
                    is_compound,
                    ref_frame_type,
                    ref_mv_count,
                    ref_mv_stack,
                    global_mv,
                    ref_idx,
                );
                keep_one_mv_stat(mv_stats, ref_mv, block_mvs[ref_idx as usize], nmvc, use_hp);
            }
        } else if mode_i == NEAREST_NEWMV as i32
            || mode_i == NEAR_NEWMV as i32
            || mode_i == NEW_NEARESTMV as i32
            || mode_i == NEW_NEARMV as i32
        {
            mv_stats.default_mvs += 1;
            let ref_idx = i32::from(mode_i == NEAREST_NEWMV as i32 || mode_i == NEAR_NEWMV as i32);
            let ref_mv = get_ref_mv_for_mv_stats(
                mode,
                ref_mv_idx,
                is_compound,
                ref_frame_type,
                ref_mv_count,
                ref_mv_stack,
                global_mv,
                ref_idx,
            );
            keep_one_mv_stat(mv_stats, ref_mv, block_mvs[ref_idx as usize], nmvc, use_hp);
        } else {
            mv_stats.default_mvs += 1 + comp_i;
        }
    }

    #[inline]
    pub(super) fn accumulate_texture_row_u8(
        mv_stats: &mut MV_STATS,
        cur_row: &[u8],
        next_row: &[u8],
    ) {
        let limit = cur_row.len().saturating_sub(1);
        for col in 0..limit {
            let c0 = i32::from(cur_row[col]);
            let horz_diff = (i32::from(cur_row[col + 1]) - c0).abs();
            let vert_diff = (i32::from(next_row[col]) - c0).abs();
            mv_stats.horz_text += horz_diff;
            mv_stats.vert_text += vert_diff;
            mv_stats.diag_text += horz_diff * vert_diff;
        }
    }

    #[inline]
    pub(super) fn accumulate_texture_row_u16(
        mv_stats: &mut MV_STATS,
        cur_row: &[u16],
        next_row: &[u16],
        bd_shift: i32,
    ) {
        let limit = cur_row.len().saturating_sub(1);
        for col in 0..limit {
            let c0 = i32::from(cur_row[col]);
            let horz_diff = (i32::from(cur_row[col + 1]) - c0).abs() >> bd_shift;
            let vert_diff = (i32::from(next_row[col]) - c0).abs() >> bd_shift;
            mv_stats.horz_text += horz_diff;
            mv_stats.vert_text += vert_diff;
            mv_stats.diag_text += horz_diff * vert_diff;
        }
    }

    pub(super) fn visit_sb_partition<FPart, FBlock>(
        mi_row: i32,
        mi_col: i32,
        mi_rows: i32,
        mi_cols: i32,
        bsize: BLOCK_SIZE,
        get_part: &FPart,
        visit_block: &mut FBlock,
    ) where
        FPart: Fn(i32, i32, BLOCK_SIZE) -> PARTITION_TYPE,
        FBlock: FnMut(i32, i32),
    {
        c_assert!(
            (bsize as i32) < BLOCK_SIZES_ALL as i32,
            c"bsize < BLOCK_SIZES_ALL",
            c"upstream/aom/av1/encoder/mv_prec.c",
            265,
            c"collect_mv_stats_sb"
        );
        if mi_row >= mi_rows || mi_col >= mi_cols {
            return;
        }
        let partition = get_part(mi_row, mi_col, bsize);
        let subsize = get_partition_subsize(bsize, partition);
        let hbs = i32::from(mi_size_wide[bsize as usize]) / 2;
        let qbs = i32::from(mi_size_wide[bsize as usize]) / 4;
        match partition as i32 {
            0 => {
                visit_block(mi_row, mi_col);
            }
            1 => {
                visit_block(mi_row, mi_col);
                visit_block(mi_row + hbs, mi_col);
            }
            2 => {
                visit_block(mi_row, mi_col);
                visit_block(mi_row, mi_col + hbs);
            }
            3 => {
                visit_sb_partition(
                    mi_row,
                    mi_col,
                    mi_rows,
                    mi_cols,
                    subsize,
                    get_part,
                    visit_block,
                );
                visit_sb_partition(
                    mi_row,
                    mi_col + hbs,
                    mi_rows,
                    mi_cols,
                    subsize,
                    get_part,
                    visit_block,
                );
                visit_sb_partition(
                    mi_row + hbs,
                    mi_col,
                    mi_rows,
                    mi_cols,
                    subsize,
                    get_part,
                    visit_block,
                );
                visit_sb_partition(
                    mi_row + hbs,
                    mi_col + hbs,
                    mi_rows,
                    mi_cols,
                    subsize,
                    get_part,
                    visit_block,
                );
            }
            4 => {
                visit_block(mi_row, mi_col);
                visit_block(mi_row, mi_col + hbs);
                visit_block(mi_row + hbs, mi_col);
            }
            5 => {
                visit_block(mi_row, mi_col);
                visit_block(mi_row + hbs, mi_col);
                visit_block(mi_row + hbs, mi_col + hbs);
            }
            6 => {
                visit_block(mi_row, mi_col);
                visit_block(mi_row + hbs, mi_col);
                visit_block(mi_row, mi_col + hbs);
            }
            7 => {
                visit_block(mi_row, mi_col);
                visit_block(mi_row, mi_col + hbs);
                visit_block(mi_row + hbs, mi_col + hbs);
            }
            8 => {
                for i in 0..4 {
                    visit_block(mi_row + i * qbs, mi_col);
                }
            }
            9 => {
                for i in 0..4 {
                    visit_block(mi_row, mi_col + i * qbs);
                }
            }
            _ => {
                c_assert!(
                    false,
                    c"0",
                    c"upstream/aom/av1/encoder/mv_prec.c",
                    326,
                    c"collect_mv_stats_sb"
                );
            }
        }
    }

    pub(super) fn visit_tile_sbs<FPart, FBlock>(
        tile_info: &TileInfo,
        mi_rows: i32,
        mi_cols: i32,
        sb_size_mi: i32,
        sb_size: BLOCK_SIZE,
        get_part: &FPart,
        visit_block: &mut FBlock,
    ) where
        FPart: Fn(i32, i32, BLOCK_SIZE) -> PARTITION_TYPE,
        FBlock: FnMut(i32, i32),
    {
        let mut mi_row = tile_info.mi_row_start;
        while mi_row < tile_info.mi_row_end {
            let mut mi_col = tile_info.mi_col_start;
            while mi_col < tile_info.mi_col_end {
                visit_sb_partition(
                    mi_row,
                    mi_col,
                    mi_rows,
                    mi_cols,
                    sb_size,
                    get_part,
                    visit_block,
                );
                mi_col += sb_size_mi;
            }
            mi_row += sb_size_mi;
        }
    }

    pub(super) fn compute_smart_mv_prec_features(
        mv_stats: &MV_STATS,
        current_q: i32,
        order_hint: i32,
        width: i32,
        height: i32,
    ) -> [f32; 18] {
        let order_diff = order_hint - mv_stats.order;
        let area = (width * height) as f32;
        let mut features = [
            current_q as f32,
            mv_stats.q as f32,
            order_diff as f32,
            mv_stats.inter_count as f32 / area,
            mv_stats.intra_count as f32 / area,
            mv_stats.default_mvs as f32 / area,
            mv_stats.mv_joint_count[0] as f32 / area,
            mv_stats.mv_joint_count[1] as f32 / area,
            mv_stats.mv_joint_count[2] as f32 / area,
            mv_stats.mv_joint_count[3] as f32 / area,
            mv_stats.last_bit_zero as f32 / area,
            mv_stats.last_bit_nonzero as f32 / area,
            mv_stats.total_mv_rate as f32 / area,
            mv_stats.hp_total_mv_rate as f32 / area,
            mv_stats.lp_total_mv_rate as f32 / area,
            mv_stats.horz_text as f32 / area,
            mv_stats.vert_text as f32 / area,
            mv_stats.diag_text as f32 / area,
        ];
        for f_idx in 0..MV_PREC_FEATURE_SIZE as usize {
            features[f_idx] = (features[f_idx] - av1_mv_prec_mean[f_idx]) / av1_mv_prec_std[f_idx];
        }
        features
    }

    #[inline]
    pub(super) fn select_high_precision_mv(
        qindex: i32,
        high_precision_mv_usage: i32,
        allows_smart_mv: bool,
        mv_stats_valid: bool,
        eval_smart: impl FnOnce() -> i32,
    ) -> i32 {
        if high_precision_mv_usage == QTR_ONLY as i32 {
            0
        } else if high_precision_mv_usage == LAST_MV_DATA as i32
            && allows_smart_mv
            && mv_stats_valid
        {
            eval_smart()
        } else {
            i32::from(qindex < HIGH_PRECISION_MV_QTHRESH)
        }
    }
}

// SAFETY: caller guarantees `cpi` has initialized `common`, `gf_frame_index`,
// and `ppi->gf_group.update_type[gf_frame_index]`.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_frame_allows_smart_mv(cpi: *const AV1_COMP) -> i32 {
    let gf_group_index = *(&raw const (*cpi).gf_frame_index) as usize;
    let ppi = *(&raw const (*cpi).ppi);
    let gf_update_type = i32::from(*(&raw const (*ppi).gf_group.update_type[gf_group_index]));
    let is_intra_only = frame_is_intra_only(&raw const (*cpi).common) != 0;
    core::frame_allows_smart_mv(is_intra_only, gf_update_type)
}

// SAFETY: caller guarantees `cpi` is valid for writes to
// `common.features.allow_high_precision_mv` and, when `td.mb.mv_costs` is
// non-null, it points to an exclusively-writable `MvCosts` allocation.
#[inline]
pub(crate) unsafe extern "C-unwind" fn av1_set_high_precision_mv(
    cpi: *mut AV1_COMP,
    allow_high_precision_mv: i32,
    cur_frame_force_integer_mv: i32,
) {
    let mv_costs = *(&raw const (*cpi).td.mb.mv_costs);
    if mv_costs.is_null() {
        return;
    }
    let copy_hp = allow_high_precision_mv != 0 && cur_frame_force_integer_mv == 0;
    *(&raw mut (*cpi).common.features.allow_high_precision_mv) = copy_hp;
    let mv_max = MV_MAX as usize;
    (*mv_costs).nmv_cost[0] = (&raw mut (*mv_costs).nmv_cost_alloc[0])
        .cast::<i32>()
        .add(mv_max);
    (*mv_costs).nmv_cost[1] = (&raw mut (*mv_costs).nmv_cost_alloc[1])
        .cast::<i32>()
        .add(mv_max);
    (*mv_costs).nmv_cost_hp[0] = (&raw mut (*mv_costs).nmv_cost_hp_alloc[0])
        .cast::<i32>()
        .add(mv_max);
    (*mv_costs).nmv_cost_hp[1] = (&raw mut (*mv_costs).nmv_cost_hp_alloc[1])
        .cast::<i32>()
        .add(mv_max);
    (*mv_costs).mv_cost_stack = if copy_hp {
        (&raw mut (*mv_costs).nmv_cost_hp).cast::<*mut i32>()
    } else {
        (&raw mut (*mv_costs).nmv_cost).cast::<*mut i32>()
    };
}

// SAFETY: caller guarantees `cpi` has initialized `common.mi_params`, `source`,
// `mbmi_ext_info`, `common.seq_params`, and `common.features`, and `mv_stats`
// and `nmvc` are exclusively writable and do not alias each other.
unsafe fn collect_mv_stats_block(
    mv_stats: &mut MV_STATS,
    nmvc: &mut nmv_context,
    cpi: *const AV1_COMP,
    mi_row: i32,
    mi_col: i32,
) {
    let cm = &raw const (*cpi).common;
    let mi_rows = *(&raw const (*cm).mi_params.mi_rows);
    let mi_cols = *(&raw const (*cm).mi_params.mi_cols);
    if mi_row >= mi_rows || mi_col >= mi_cols {
        return;
    }
    let mi_stride = *(&raw const (*cm).mi_params.mi_stride);
    let mi_grid_base = *(&raw const (*cm).mi_params.mi_grid_base);
    let mbmi = *mi_grid_base.offset((mi_row * mi_stride + mi_col) as isize);

    let ref_frame = *(&raw const (*mbmi).ref_frame);
    let is_inter = (*mbmi).use_intrabc() != 0 || i32::from(ref_frame[0]) > INTRA_FRAME;
    if !is_inter {
        mv_stats.intra_count += 1;
        return;
    }

    let mi_alloc_bsize = *(&raw const (*cm).mi_params.mi_alloc_bsize);
    let ext_stride = *(&raw const (*cpi).mbmi_ext_info.stride);
    let ext_idx = get_mi_ext_idx(mi_row, mi_col, mi_alloc_bsize, ext_stride);
    let mbmi_ext_frame = (*(&raw const (*cpi).mbmi_ext_info.frame_base)).offset(ext_idx as isize);

    let mode = *(&raw const (*mbmi).mode);
    let is_compound = i32::from(ref_frame[1]) > INTRA_FRAME;
    let ref_mv_idx = i32::from((*mbmi).ref_mv_idx());
    let ref_frame_type = av1_ref_frame_type(ref_frame.as_ptr()) as usize;
    let block_mvs = [
        *(&raw const (*mbmi).mv[0].as_mv),
        *(&raw const (*mbmi).mv[1].as_mv),
    ];
    let ref_mv_count = *(&raw const (*mbmi_ext_frame).ref_mv_count);
    let raw_stack = &*(&raw const (*mbmi_ext_frame).ref_mv_stack);
    let mut stack = [core::CandMv {
        this_mv: MV { row: 0, col: 0 },
        comp_mv: MV { row: 0, col: 0 },
    }; USABLE_REF_MV_STACK_SIZE as usize];
    for (dst, src) in stack.iter_mut().zip(raw_stack.iter()) {
        *dst = core::CandMv {
            this_mv: src.this_mv.as_mv,
            comp_mv: src.comp_mv.as_mv,
        };
    }
    // `global_mvs` has length `REF_FRAMES` (8) and is only read for single-reference
    // blocks; compound reference frame types (`ref_frame_type >= REF_FRAMES`) never
    // consult `global_mvs` (matching upstream `mv_prec.c:34-43`).
    let global_mv = if is_compound {
        MV { row: 0, col: 0 }
    } else {
        (*(&raw const (*mbmi_ext_frame).global_mvs[ref_frame_type])).as_mv
    };
    let use_hp = *(&raw const (*cm).features.allow_high_precision_mv);

    core::collect_block_mv_stats(
        mv_stats,
        nmvc,
        use_hp,
        mode,
        ref_mv_idx,
        is_compound,
        ref_frame_type,
        block_mvs,
        ref_mv_count,
        &stack,
        global_mv,
    );

    let bsize = *(&raw const (*mbmi).bsize);
    let num_rows = i32::from(block_size_high[bsize as usize]);
    let num_cols = i32::from(block_size_wide[bsize as usize]) as usize;
    let source = *(&raw const (*cpi).source);
    let y_stride = *(&raw const (*source).c2rust_unnamed_3.c2rust_unnamed.y_stride) as isize;
    let y_buffer = *(&raw const (*source).c2rust_unnamed_4.c2rust_unnamed.y_buffer);
    let px_row = (4 * mi_row) as isize;
    let px_col = (4 * mi_col) as isize;
    let buf_is_hbd = (*(&raw const (*source).flags) & YV12_FLAG_HIGHBITDEPTH) != 0;
    let seq_params = *(&raw const (*cm).seq_params);
    let bd = *(&raw const (*seq_params).bit_depth) as i32;

    if buf_is_hbd {
        let base = CONVERT_TO_SHORTPTR(y_buffer)
            .cast_const()
            .offset(px_row * y_stride + px_col);
        let bd_shift = bd - 8;
        for row in 0..(num_rows - 1) as isize {
            let cur_row = ::core::slice::from_raw_parts(base.offset(row * y_stride), num_cols);
            let next_row =
                ::core::slice::from_raw_parts(base.offset((row + 1) * y_stride), num_cols);
            core::accumulate_texture_row_u16(mv_stats, cur_row, next_row, bd_shift);
        }
    } else {
        let base = y_buffer.cast_const().offset(px_row * y_stride + px_col);
        for row in 0..(num_rows - 1) as isize {
            let cur_row = ::core::slice::from_raw_parts(base.offset(row * y_stride), num_cols);
            let next_row =
                ::core::slice::from_raw_parts(base.offset((row + 1) * y_stride), num_cols);
            core::accumulate_texture_row_u8(mv_stats, cur_row, next_row);
        }
    }
}

// SAFETY: caller guarantees `cpi` is a valid encoder instance whose tiles,
// `tile_data`, `common.fc`, `mi_params`, `source`, and `mbmi_ext_info` are
// initialized and no concurrent tile workers are running.
pub unsafe extern "C-unwind" fn av1_collect_mv_stats(cpi: *mut AV1_COMP, current_q: i32) {
    let cm = &raw const (*cpi).common;
    let tile_cols = *(&raw const (*cm).tiles.cols);
    let tile_rows = *(&raw const (*cm).tiles.rows);
    let mi_rows = *(&raw const (*cm).mi_params.mi_rows);
    let mi_cols = *(&raw const (*cm).mi_params.mi_cols);
    let seq_params = *(&raw const (*cm).seq_params);
    let sb_size_mi = *(&raw const (*seq_params).mib_size);
    let sb_size = *(&raw const (*seq_params).sb_size);
    let tile_data = *(&raw const (*cpi).tile_data);
    let fc = *(&raw const (*cm).fc);

    let mut stats = *(&raw const (*cpi).mv_stats);
    for tile_row in 0..tile_rows {
        let mut tile_info = TileInfo {
            mi_row_start: 0,
            mi_row_end: 0,
            mi_col_start: 0,
            mi_col_end: 0,
            tile_row: 0,
            tile_col: 0,
        };
        av1_tile_set_row(&raw mut tile_info, cm, tile_row);
        for tile_col in 0..tile_cols {
            let tile_idx = (tile_row * tile_cols + tile_col) as isize;
            av1_tile_set_col(&raw mut tile_info, cm, tile_col);
            let td_tile = tile_data.offset(tile_idx);
            *(&raw mut (*td_tile).tctx) = *fc;
            *(&raw mut (*cpi).td.mb.e_mbd.tile_ctx) = &raw mut (*td_tile).tctx;
            let nmvc = &mut *(&raw mut (*td_tile).tctx.nmvc);
            let get_part = |r: i32, c: i32, bs: BLOCK_SIZE| get_partition(cm, r, c, bs);
            let mut visit_block = |r: i32, c: i32| {
                collect_mv_stats_block(&mut stats, nmvc, cpi as *const AV1_COMP, r, c);
            };
            core::visit_tile_sbs(
                &tile_info,
                mi_rows,
                mi_cols,
                sb_size_mi,
                sb_size,
                &get_part,
                &mut visit_block,
            );
        }
    }
    stats.q = current_q;
    stats.order = *(&raw const (*cpi).common.current_frame.order_hint) as i32;
    stats.valid = 1;
    *(&raw mut (*cpi).mv_stats) = stats;
}

// SAFETY: caller guarantees `cpi` is valid for reading `common`, `sf.hl_sf`,
// `mv_stats`, and `ppi->gf_group`, and for updating `common.features` and
// `td.mb.mv_costs` via `av1_set_high_precision_mv`.
pub unsafe extern "C-unwind" fn av1_pick_and_set_high_precision_mv(
    cpi: *mut AV1_COMP,
    qindex: i32,
) {
    let usage = *(&raw const (*cpi).sf.hl_sf.high_precision_mv_usage) as i32;
    let allows_smart =
        usage == LAST_MV_DATA as i32 && av1_frame_allows_smart_mv(cpi as *const AV1_COMP) != 0;
    let mv_stats = *(&raw const (*cpi).mv_stats);
    let use_hp =
        core::select_high_precision_mv(qindex, usage, allows_smart, mv_stats.valid != 0, || {
            let order_hint = *(&raw const (*cpi).common.current_frame.order_hint) as i32;
            let width = *(&raw const (*cpi).common.width);
            let height = *(&raw const (*cpi).common.height);
            let features =
                core::compute_smart_mv_prec_features(&mv_stats, qindex, order_hint, width, height);
            let mut score = 0.0f32;
            av1_nn_predict.expect("non-null function pointer")(
                features.as_ptr(),
                &raw const AV1_MV_PREC_DNN_CONFIG.0,
                1,
                &raw mut score,
            );
            i32::from(score >= 0.0f32)
        });
    let force_int = i32::from(*(&raw const (*cpi).common.features.cur_frame_force_integer_mv));
    av1_set_high_precision_mv(cpi, use_hp, force_int);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_nmv_context() -> nmv_context {
        let comp = nmv_component {
            classes_cdf: [
                28672, 24576, 20480, 16384, 12288, 8192, 6144, 4096, 2048, 1024, 0, 0,
            ],
            class0_fp_cdf: [[24576, 16384, 8192, 0, 0], [24576, 16384, 8192, 0, 0]],
            fp_cdf: [24576, 16384, 8192, 0, 0],
            sign_cdf: [16384, 0, 0],
            class0_hp_cdf: [16384, 0, 0],
            hp_cdf: [16384, 0, 0],
            class0_cdf: [16384, 0, 0],
            bits_cdf: [[16384, 0, 0]; 10],
        };
        nmv_context {
            joints_cdf: [24576, 16384, 8192, 0, 0],
            comps: [comp, comp],
        }
    }

    #[test]
    fn frame_allows_smart_mv_excludes_intra_and_overlay() {
        assert_eq!(core::frame_allows_smart_mv(true, ARF_UPDATE as i32), 0);
        assert_eq!(core::frame_allows_smart_mv(false, OVERLAY_UPDATE as i32), 0);
        assert_eq!(
            core::frame_allows_smart_mv(false, INTNL_OVERLAY_UPDATE as i32),
            0
        );
        assert_eq!(core::frame_allows_smart_mv(false, LF_UPDATE as i32), 1);
    }

    #[test]
    fn keep_one_mv_stat_tracks_hp_and_lp_rates() {
        let mut stats: MV_STATS = unsafe { ::core::mem::zeroed() };
        let mut nmvc = sample_nmv_context();
        let ref_mv = MV { row: 0, col: 0 };
        let cur_mv = MV { row: 1, col: -5 };
        core::keep_one_mv_stat(&mut stats, ref_mv, cur_mv, &mut nmvc, true);
        assert_eq!(stats.mv_joint_count[MV_JOINT_HNZVNZ as usize], 1);
        assert_eq!(stats.last_bit_zero, 2);
        assert_eq!(stats.last_bit_nonzero, 0);
        assert!(stats.hp_total_mv_rate > stats.lp_total_mv_rate);
        assert_eq!(nmvc.joints_cdf[MV_JOINTS as usize], 1);
    }

    #[test]
    fn texture_row_accumulation_u8_and_u16_match() {
        let mut s8: MV_STATS = unsafe { ::core::mem::zeroed() };
        core::accumulate_texture_row_u8(&mut s8, &[10, 14, 20, 18], &[13, 19, 25, 20]);
        // col=0: h=4, v=3, d=12; col=1: h=6, v=5, d=30; col=2: h=2, v=5, d=10
        assert_eq!((s8.horz_text, s8.vert_text, s8.diag_text), (12, 13, 52));

        let mut s10: MV_STATS = unsafe { ::core::mem::zeroed() };
        core::accumulate_texture_row_u16(&mut s10, &[40, 56, 80, 72], &[52, 76, 100, 80], 2);
        assert_eq!((s10.horz_text, s10.vert_text, s10.diag_text), (12, 13, 52));
    }

    #[test]
    fn smart_mv_prec_features_and_selection() {
        let mut stats: MV_STATS = unsafe { ::core::mem::zeroed() };
        stats.q = 120;
        stats.order = 4;
        stats.inter_count = 32;
        stats.intra_count = 4;
        stats.valid = 1;
        let feats = core::compute_smart_mv_prec_features(&stats, 128, 8, 64, 64);
        assert!(feats.iter().all(|v| v.is_finite()));

        assert_eq!(
            core::select_high_precision_mv(10, QTR_ONLY as i32, true, true, || 1),
            0
        );
        assert_eq!(
            core::select_high_precision_mv(200, LAST_MV_DATA as i32, true, true, || 1),
            1
        );
        assert_eq!(
            core::select_high_precision_mv(
                HIGH_PRECISION_MV_QTHRESH - 1,
                QTR_ONLY as i32 + 10,
                false,
                false,
                || 0,
            ),
            1
        );
    }

    #[test]
    fn visit_sb_partition_splits_recursively() {
        let mut visited = Vec::new();
        let tile = TileInfo {
            mi_row_start: 0,
            mi_row_end: 16,
            mi_col_start: 0,
            mi_col_end: 16,
            tile_row: 0,
            tile_col: 0,
        };
        let get_part = |_r: i32, _c: i32, bs: BLOCK_SIZE| -> PARTITION_TYPE {
            if bs == BLOCK_64X64 {
                PARTITION_SPLIT as PARTITION_TYPE
            } else {
                PARTITION_NONE as PARTITION_TYPE
            }
        };
        core::visit_tile_sbs(&tile, 16, 16, 16, BLOCK_64X64, &get_part, &mut |r, c| {
            visited.push((r, c))
        });
        assert_eq!(visited, vec![(0, 0), (0, 8), (8, 0), (8, 8)]);
    }

    #[test]
    fn collect_mv_stats_block_handles_compound_ref_frame_type() {
        let mut cpi = Box::<AV1_COMP>::new_uninit();
        let cpi_ptr = cpi.as_mut_ptr();

        let mut mbmi: MB_MODE_INFO = unsafe { ::core::mem::zeroed() };
        mbmi.bsize = BLOCK_8X8;
        mbmi.mode = NEW_NEWMV as PREDICTION_MODE;
        mbmi.ref_frame = [
            LAST_FRAME as MV_REFERENCE_FRAME,
            GOLDEN_FRAME as MV_REFERENCE_FRAME,
        ];
        mbmi.mv[0] = int_mv {
            as_mv: MV { row: 4, col: -2 },
        };
        mbmi.mv[1] = int_mv {
            as_mv: MV { row: -6, col: 8 },
        };
        let rft = unsafe { av1_ref_frame_type(mbmi.ref_frame.as_ptr()) } as usize;
        assert!(rft >= REF_FRAMES as usize);

        let mut mi_grid = [&raw mut mbmi];

        let mut ext: MB_MODE_INFO_EXT_FRAME = unsafe { ::core::mem::zeroed() };
        ext.ref_mv_count = 1;
        ext.ref_mv_stack[0].this_mv = int_mv {
            as_mv: MV { row: 2, col: 0 },
        };
        ext.ref_mv_stack[0].comp_mv = int_mv {
            as_mv: MV { row: -2, col: 4 },
        };

        let mut seq_params: SequenceHeader = unsafe { ::core::mem::zeroed() };
        seq_params.bit_depth = AOM_BITS_8;

        let mut y_buf = [0u8; 8 * 8];
        for r in 0..8 {
            for c in 0..8 {
                y_buf[r * 8 + c] = (r * 10 + c * 3) as u8;
            }
        }
        let mut src_buf: YV12_BUFFER_CONFIG = unsafe { ::core::mem::zeroed() };
        src_buf.c2rust_unnamed_3.c2rust_unnamed.y_stride = 8;
        src_buf.c2rust_unnamed_4.c2rust_unnamed.y_buffer = y_buf.as_mut_ptr();
        src_buf.flags = 0;

        unsafe {
            (&raw mut (*cpi_ptr).common.mi_params.mi_rows).write(2);
            (&raw mut (*cpi_ptr).common.mi_params.mi_cols).write(2);
            (&raw mut (*cpi_ptr).common.mi_params.mi_grid_base).write(mi_grid.as_mut_ptr());
            (&raw mut (*cpi_ptr).common.mi_params.mi_stride).write(1);
            (&raw mut (*cpi_ptr).common.mi_params.mi_alloc_bsize).write(BLOCK_8X8);
            (&raw mut (*cpi_ptr).common.features.allow_high_precision_mv).write(true);
            (&raw mut (*cpi_ptr).common.seq_params).write(&raw mut seq_params);
            (&raw mut (*cpi_ptr).mbmi_ext_info.stride).write(1);
            (&raw mut (*cpi_ptr).mbmi_ext_info.frame_base).write(&raw mut ext);
            (&raw mut (*cpi_ptr).source).write(&raw mut src_buf);
        }

        let mut stats: MV_STATS = unsafe { ::core::mem::zeroed() };
        let mut nmvc = sample_nmv_context();
        unsafe {
            collect_mv_stats_block(&mut stats, &mut nmvc, cpi_ptr.cast_const(), 0, 0);
        }
        assert_eq!(stats.inter_count, 1);
        assert_eq!(stats.intra_count, 0);
        assert_eq!(stats.mv_joint_count[MV_JOINT_HNZVNZ as usize], 2);
        assert!(stats.horz_text > 0 && stats.vert_text > 0 && stats.diag_text > 0);
    }

    #[test]
    #[cfg(all(feature = "encode", not(miri)))]
    fn multiframe_good_quality_speed2_compound_mv_stats_succeeds() {
        use crate::{
            EncodeConfig, EncodeFlags, Encoder, EncoderControl, Frame, Packet, PixelFormat,
            RateControlMode, Usage,
        };

        let w = 64u32;
        let h = 64u32;
        let mut cfg = EncodeConfig::default_for(Usage::GoodQuality).unwrap();
        cfg.set_size(w, h)
            .set_threads(1)
            .set_limit(8)
            .set_lag_in_frames(10)
            .set_end_usage(RateControlMode::Q);
        let mut enc = Encoder::open(&cfg).unwrap();
        enc.set_control(EncoderControl::CpuUsed(2)).unwrap();
        enc.set_control(EncoderControl::CqLevel(32)).unwrap();

        let u = vec![128u8; ((w / 2) * (h / 2)) as usize];
        let v = vec![128u8; ((w / 2) * (h / 2)) as usize];
        let mut total_bytes = 0usize;
        let mut frame_packets = 0usize;
        for f in 0..8u32 {
            let mut y = vec![0u8; (w * h) as usize];
            for row in 0..h as usize {
                for col in 0..w as usize {
                    let sr = row.wrapping_add((f as usize) * 2);
                    let sc = col.wrapping_add((f as usize) * 3);
                    let block = ((sr / 8) ^ (sc / 8)) & 3;
                    y[row * w as usize + col] =
                        (20 + ((sr * 5 + sc * 7 + block * 31) & 0xbf)) as u8;
                }
            }
            let frame = Frame::from_u8(
                w,
                h,
                PixelFormat::I420,
                [&y, &u, &v],
                [w as usize, (w / 2) as usize, (w / 2) as usize],
            )
            .unwrap();
            let mut pkts = enc
                .encode(&frame, i64::from(f), 1, EncodeFlags::NONE)
                .unwrap();
            while let Some(pkt) = pkts.next_packet() {
                if let Packet::Frame(fp) = pkt {
                    frame_packets += 1;
                    total_bytes += fp.data.len();
                }
            }
        }
        loop {
            let mut got_packet = false;
            let mut pkts = enc.flush(-1, 0, EncodeFlags::NONE).unwrap();
            while let Some(pkt) = pkts.next_packet() {
                got_packet = true;
                if let Packet::Frame(fp) = pkt {
                    frame_packets += 1;
                    total_bytes += fp.data.len();
                }
            }
            if !got_packet {
                break;
            }
        }
        assert!(
            frame_packets >= 8,
            "expected >= 8 emitted frame packets, got {frame_packets}"
        );
        assert!(total_bytes > 0);
    }
}
