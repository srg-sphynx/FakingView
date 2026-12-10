//! Ready-made symbol lists a screen can start from, beside the user's own watchlists. They are
//! lists of liquid markets, not index memberships: an index rebalances, these stay as written.

use crate::model::{DataSource, InstrumentId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Market {
    /// NSE equities, on whichever Indian broker feed the user has connected.
    India,
    /// US equities on Alpaca's IEX feed.
    UnitedStates,
    /// Spot pairs on Binance, which needs no account.
    Crypto,
}

pub struct Universe {
    /// Stable: saved with the screen.
    pub id: &'static str,
    pub name: &'static str,
    pub detail: &'static str,
    pub market: Market,
    symbols: &'static [&'static str],
}

impl Universe {
    pub fn len(&self) -> usize {
        self.symbols.len()
    }

    /// The providers that can scan it, the default first.
    pub fn sources(&self) -> &'static [DataSource] {
        match self.market {
            Market::India => &[DataSource::IndMoney, DataSource::Kite, DataSource::Groww],
            Market::UnitedStates => &[DataSource::Alpaca],
            Market::Crypto => &[DataSource::Binance],
        }
    }

    /// The list on `source`; a source it cannot be scanned on falls back to its default.
    pub fn markets(&self, source: DataSource) -> Vec<InstrumentId> {
        let source = if self.sources().contains(&source) {
            source
        } else {
            self.sources()[0]
        };
        self.symbols
            .iter()
            .map(|symbol| match self.market {
                Market::India => InstrumentId::new(source, format!("NSE:{symbol}")),
                Market::UnitedStates | Market::Crypto => InstrumentId::new(source, *symbol),
            })
            .collect()
    }
}

pub fn find(id: &str) -> Option<&'static Universe> {
    ALL.iter().find(|universe| universe.id == id)
}

pub static ALL: [Universe; 4] = [
    Universe {
        id: "india-large-caps",
        name: "India large caps",
        detail: "50 of the most traded NSE blue chips",
        market: Market::India,
        symbols: &[
            "RELIANCE",
            "HDFCBANK",
            "ICICIBANK",
            "INFY",
            "TCS",
            "BHARTIARTL",
            "SBIN",
            "LT",
            "ITC",
            "AXISBANK",
            "KOTAKBANK",
            "HINDUNILVR",
            "BAJFINANCE",
            "MARUTI",
            "SUNPHARMA",
            "HCLTECH",
            "NTPC",
            "TITAN",
            "ULTRACEMCO",
            "POWERGRID",
            "ONGC",
            "ASIANPAINT",
            "TATASTEEL",
            "ADANIPORTS",
            "ADANIENT",
            "BAJAJFINSV",
            "WIPRO",
            "NESTLEIND",
            "JSWSTEEL",
            "COALINDIA",
            "GRASIM",
            "TECHM",
            "HINDALCO",
            "CIPLA",
            "DRREDDY",
            "EICHERMOT",
            "BAJAJ-AUTO",
            "BEL",
            "TRENT",
            "SBILIFE",
            "HDFCLIFE",
            "APOLLOHOSP",
            "TATACONSUM",
            "SHRIRAMFIN",
            "HEROMOTOCO",
            "INDUSINDBK",
            "JIOFIN",
            "ETERNAL",
            "DMART",
            "HAL",
        ],
    },
    Universe {
        id: "india-midcap-movers",
        name: "India midcap movers",
        detail: "30 actively traded NSE midcaps",
        market: Market::India,
        symbols: &[
            "PERSISTENT",
            "DIXON",
            "POLYCAB",
            "COFORGE",
            "KPITTECH",
            "MPHASIS",
            "CUMMINSIND",
            "BSE",
            "CDSL",
            "IRCTC",
            "TATAPOWER",
            "SUZLON",
            "PFC",
            "RECLTD",
            "BHEL",
            "IDFCFIRSTB",
            "FEDERALBNK",
            "AUBANK",
            "LUPIN",
            "AUROPHARMA",
            "VOLTAS",
            "GODREJPROP",
            "OBEROIRLTY",
            "ASHOKLEY",
            "TVSMOTOR",
            "ABCAPITAL",
            "MAXHEALTH",
            "INDHOTEL",
            "ASTRAL",
            "PAGEIND",
        ],
    },
    Universe {
        id: "us-mega-caps",
        name: "US mega caps",
        detail: "30 of the largest US stocks",
        market: Market::UnitedStates,
        symbols: &[
            "AAPL", "MSFT", "NVDA", "AMZN", "GOOGL", "META", "TSLA", "AVGO", "BRK.B", "JPM", "LLY",
            "V", "UNH", "XOM", "MA", "COST", "HD", "PG", "JNJ", "NFLX", "ABBV", "CRM", "AMD",
            "BAC", "ORCL", "KO", "PEP", "ADBE", "WMT", "CVX",
        ],
    },
    Universe {
        id: "crypto-majors",
        name: "Crypto majors",
        detail: "30 large USDT pairs · no account needed",
        market: Market::Crypto,
        symbols: &[
            "BTCUSDT",
            "ETHUSDT",
            "BNBUSDT",
            "SOLUSDT",
            "XRPUSDT",
            "DOGEUSDT",
            "ADAUSDT",
            "TRXUSDT",
            "AVAXUSDT",
            "LINKUSDT",
            "DOTUSDT",
            "SHIBUSDT",
            "LTCUSDT",
            "BCHUSDT",
            "NEARUSDT",
            "UNIUSDT",
            "APTUSDT",
            "ICPUSDT",
            "ETCUSDT",
            "FILUSDT",
            "ATOMUSDT",
            "ARBUSDT",
            "OPUSDT",
            "INJUSDT",
            "SUIUSDT",
            "AAVEUSDT",
            "HBARUSDT",
            "XLMUSDT",
            "RENDERUSDT",
            "PEPEUSDT",
        ],
    },
];
