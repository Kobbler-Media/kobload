class Ui {
	findOpen = $state(false);
	findQuery = $state('');

	openFind(query = '') {
		this.findQuery = query;
		this.findOpen = true;
	}
}

export const ui = new Ui();
